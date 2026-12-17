#!/usr/bin/env bash
set -Eeuo pipefail

archive_directory="build"
report_path="virustotal-release.json"
poll_interval_seconds=30
max_analysis_wait_seconds=1200
max_scan_seconds=1500
minimum_request_interval_seconds=16
maximum_file_size_bytes=$((650 * 1000 * 1000))
upload_url_threshold_bytes=$((32 * 1000 * 1000))
receive_artifacts=false
receiving_complete=true
max_artifact_wait_seconds=3600
script_directory="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

while (($#)); do
  case "$1" in
    --receive-artifacts)
      receive_artifacts=true
      receiving_complete=false
      shift
      ;;
    --archive-directory)
      archive_directory="${2:?Missing value for --archive-directory}"
      shift 2
      ;;
    --report-path)
      report_path="${2:?Missing value for --report-path}"
      shift 2
      ;;
    *)
      printf 'Unknown argument: %s\n' "$1" >&2
      exit 2
      ;;
  esac
done

mkdir -p "$(dirname -- "$report_path")"

scan_results='[]'
global_errors='[]'
last_api_request_epoch=0
api_http_status='000'
api_error_message=''
temporary_directory=''
scan_deadline=0
report_finalized=false
pending_names=()
pending_hashes=()
pending_ids=()
pending_deadlines=()
pending_next_polls=()

cleanup() {
  if [[ -n "$temporary_directory" && -d "$temporary_directory" ]]; then
    rm -rf -- "$temporary_directory"
  fi
}

finish() {
  local exit_code=$?
  trap - EXIT INT TERM
  if [[ "$report_finalized" != true ]] && command -v jq >/dev/null 2>&1; then
    append_global_error "VirusTotal scan was interrupted before completion (exit $exit_code)."
    write_report || true
    ((exit_code != 0)) || exit_code=1
  fi
  cleanup
  exit "$exit_code"
}
trap finish EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

append_global_error() {
  local message="$1"
  global_errors="$(jq -c --arg message "$message" '. + [$message]' <<<"$global_errors")"
}

append_scan_result() {
  local result_json="$1"
  # Full Analysis responses can exceed the OS argument-size limit. Feed JSON
  # through stdin rather than passing accumulated reports as command arguments.
  scan_results="$(printf '%s\n%s\n' "$scan_results" "$result_json" | jq -cs '
    .[1] as $result | .[0] |
    if any(.[]; .archive == $result.archive) then
      map(if .archive == $result.archive then . + $result else . end)
    else . + [$result] end')"
  write_report
}

api_request() {
  local output_path="$1"
  shift

  local now
  local wait_seconds
  now="$(date +%s)"
  if ((last_api_request_epoch > 0)); then
    wait_seconds=$((minimum_request_interval_seconds - (now - last_api_request_epoch)))
    if ((wait_seconds > 0)); then
      sleep "$wait_seconds"
    fi
  fi
  last_api_request_epoch="$(date +%s)"

  local remaining=$((scan_deadline - last_api_request_epoch))
  if ((remaining <= 0)); then
    api_http_status='000'
    api_error_message='The shared VirusTotal scan deadline was reached.'
    return 1
  fi
  local request_timeout=300
  ((remaining >= request_timeout)) || request_timeout=$remaining

  local http_status
  if ! http_status="$(curl \
    --silent \
    --show-error \
    --connect-timeout 15 \
    --max-time "$request_timeout" \
    --output "$output_path" \
    --write-out '%{http_code}' \
    --header "x-apikey: $VT_API_KEY" \
    --header 'accept: application/json' \
    "$@")"; then
    api_http_status='000'
    api_error_message='The VirusTotal API request could not be completed.'
    return 1
  fi

  api_http_status="$http_status"
  if [[ "$http_status" == 2?? ]]; then
    api_error_message=''
    return 0
  fi

  api_error_message="$(jq -r '(.error.message // .error // .message // "The API returned an HTTP error.") | tostring | .[0:400]' "$output_path" 2>/dev/null || true)"
  if [[ -z "$api_error_message" ]]; then
    api_error_message='The API returned an HTTP error without a readable message.'
  fi
  return 1
}

make_error_result() {
  local archive_name="$1"
  local sha256="$2"
  local message="$3"

  jq -cn \
    --arg archive "$archive_name" \
    --arg sha256 "$sha256" \
    --arg error "$message" \
    '{archive:$archive, sha256:(if $sha256 == "" then null else $sha256 end), status:"error", finding_count:0, stats:null, findings:[], report_url:(if $sha256 == "" then null else "https://www.virustotal.com/gui/file/" + $sha256 end), error:$error}'
}

make_scan_result() {
  local response_path="$1"
  local archive_name="$2"
  local sha256="$3"
  local source="$4"

  jq -ce \
    --arg archive "$archive_name" \
    --arg sha256 "$sha256" \
    --arg source "$source" \
    --arg completed_at "$(date -u +'%Y-%m-%dT%H:%M:%SZ')" \
    --slurpfile api_response "$response_path" \
    '
      .data.attributes as $attributes
      | ($attributes.last_analysis_stats // $attributes.stats // null) as $raw_stats
      | if ($raw_stats | type) != "object" or ($raw_stats | length) == 0 then
          error("VirusTotal completed without last_analysis_stats.")
        else
          ($attributes.last_analysis_results // $attributes.results // {}) as $results
          | {
              archive: $archive,
              sha256: $sha256,
              source: $source,
              status: (if (($raw_stats.malicious // 0) | tonumber? // 0) > 0 then "findings" elif (($raw_stats.suspicious // 0) | tonumber? // 0) > 0 then "warning" else "clean" end),
              finding_count: ((($raw_stats.malicious // 0) | tonumber? // 0) + (($raw_stats.suspicious // 0) | tonumber? // 0)),
              stats: {
                malicious: (($raw_stats.malicious // 0) | tonumber? // 0),
                suspicious: (($raw_stats.suspicious // 0) | tonumber? // 0),
                undetected: (($raw_stats.undetected // 0) | tonumber? // 0),
                harmless: (($raw_stats.harmless // 0) | tonumber? // 0),
                timeout: (($raw_stats.timeout // 0) | tonumber? // 0),
                confirmed_timeout: (($raw_stats["confirmed-timeout"] // 0) | tonumber? // 0),
                failure: (($raw_stats.failure // 0) | tonumber? // 0),
                type_unsupported: (($raw_stats["type-unsupported"] // 0) | tonumber? // 0),
                other: (($raw_stats.other // 0) | tonumber? // 0)
              },
              analysis_date: ($attributes.last_analysis_date // $attributes.date // $completed_at),
              report_url: ("https://www.virustotal.com/gui/file/" + $sha256),
              api_response_type: "analysis",
              api_response: $api_response[0],
              findings: [
                ($results | to_entries[]? | select(.value.category == "malicious" or .value.category == "suspicious"))
                | {
                    level: .value.category,
                    title: (.value.engine_name // .key),
                    message: (.value.result // .value.category),
                    location: $archive
                  }
              ],
              error: null
            }
        end
    ' "$response_path"
}

submit_archive() {
  local archive_path="$1"
  local archive_name
  local sha256
  local archive_size
  local response_path="$temporary_directory/response.json"
  local upload_url_path="$temporary_directory/upload-url.json"
  local upload_url
  local analysis_id

  archive_name="$(basename -- "$archive_path")"
  if ! sha256="$(sha256sum -- "$archive_path" | awk '{print $1}')"; then
    append_scan_result "$(make_error_result "$archive_name" '' 'Could not calculate the release archive SHA-256.')"
    return 1
  fi

  archive_size="$(stat -c '%s' -- "$archive_path")"
  append_scan_result "$(make_error_result "$archive_name" "$sha256" 'Upload or analysis has not completed.')"
  printf 'VirusTotal upload: %s (%s bytes, SHA-256 %s).\n' "$archive_name" "$archive_size" "$sha256"
  if ((archive_size > maximum_file_size_bytes)); then
    append_scan_result "$(make_error_result "$archive_name" "$sha256" 'The release archive exceeds VirusTotal’s documented 650 MB upload limit.')"
    return 1
  fi

  if ((archive_size > upload_url_threshold_bytes)); then
    if ! api_request "$upload_url_path" --request GET 'https://www.virustotal.com/api/v3/files/upload_url'; then
      append_scan_result "$(make_error_result "$archive_name" "$sha256" "Could not obtain the large-file upload URL. HTTP $api_http_status: $api_error_message")"
      return 1
    fi
    upload_url="$(jq -r '.data // empty' "$upload_url_path")"
    if [[ -z "$upload_url" ]]; then
      append_scan_result "$(make_error_result "$archive_name" "$sha256" 'VirusTotal did not return a large-file upload URL.')"
      return 1
    fi
  else
    upload_url='https://www.virustotal.com/api/v3/files'
  fi

  if ! api_request "$response_path" --request POST --form "file=@$archive_path;type=application/octet-stream" "$upload_url"; then
    append_scan_result "$(make_error_result "$archive_name" "$sha256" "VirusTotal file upload failed with HTTP $api_http_status: $api_error_message")"
    return 1
  fi

  analysis_id="$(jq -r '.data.id // empty' "$response_path")"
  if [[ -z "$analysis_id" ]]; then
    append_scan_result "$(make_error_result "$archive_name" "$sha256" 'VirusTotal accepted the upload without returning an analysis ID.')"
    return 1
  fi
  local submitted_at
  submitted_at="$(date +%s)"
  pending_names+=("$archive_name")
  pending_hashes+=("$sha256")
  pending_ids+=("$analysis_id")
  pending_deadlines+=("$((submitted_at + max_analysis_wait_seconds))")
  pending_next_polls+=("$((submitted_at + poll_interval_seconds))")
  append_scan_result "$(make_error_result "$archive_name" "$sha256" 'Analysis is pending.' |
    jq -c --arg id "$analysis_id" '. + {analysis_id:$id, source:"new_analysis"}')"
  printf 'VirusTotal submitted: %s (analysis %s).\n' "$archive_name" "$analysis_id"
}

poll_analyses() {
  local once="${1:-false}"
  local index now remaining active next_poll encoded_id analysis_status result_json
  local analysis_path="$temporary_directory/analysis.json"
  while true; do
    active=0
    next_poll=$scan_deadline
    for index in "${!pending_ids[@]}"; do
      [[ -n "${pending_ids[index]}" ]] || continue
      now="$(date +%s)"
      if ((now >= scan_deadline || now >= pending_deadlines[index])); then
        append_scan_result "$(make_error_result "${pending_names[index]}" "${pending_hashes[index]}" 'VirusTotal analysis exceeded the per-file or shared scan deadline.')"
        printf 'VirusTotal timed out: %s.\n' "${pending_names[index]}" >&2
        pending_ids[index]=''
        continue
      fi
      active=$((active + 1))
      if ((now >= pending_next_polls[index])); then
        encoded_id="$(jq -rn --arg id "${pending_ids[index]}" '$id | @uri')"
        if api_request "$analysis_path" --request GET "https://www.virustotal.com/api/v3/analyses/$encoded_id"; then
          analysis_status="$(jq -r '.data.attributes.status // empty' "$analysis_path" 2>/dev/null || true)"
          printf 'VirusTotal analysis: %s = %s.\n' "${pending_names[index]}" "${analysis_status:-missing}"
          case "$analysis_status" in
            completed)
              if ! result_json="$(make_scan_result "$analysis_path" "${pending_names[index]}" "${pending_hashes[index]}" 'new_analysis')"; then
                result_json="$(make_error_result "${pending_names[index]}" "${pending_hashes[index]}" 'VirusTotal completed the analysis without usable statistics.')"
              fi
              append_scan_result "$result_json"
              pending_ids[index]=''
              active=$((active - 1))
              continue
              ;;
            queued|in-progress) ;;
            *)
              append_scan_result "$(make_error_result "${pending_names[index]}" "${pending_hashes[index]}" "VirusTotal returned an unexpected analysis state: ${analysis_status:-missing}.")"
              pending_ids[index]=''
              active=$((active - 1))
              continue
              ;;
          esac
        elif [[ "$api_http_status" == '404' ]]; then
          printf 'VirusTotal analysis is not available yet: %s (HTTP 404).\n' "${pending_names[index]}" >&2
        elif [[ "$api_http_status" == '429' ]]; then
          # A quota is shared by all files. Stop rather than consume it with
          # every pending analysis. Pending reports remain explicit errors.
          append_global_error "VirusTotal quota exhausted (HTTP 429): $api_error_message"
          write_report
          return 0
        else
          append_scan_result "$(make_error_result "${pending_names[index]}" "${pending_hashes[index]}" "VirusTotal analysis polling failed with HTTP $api_http_status: $api_error_message")"
          pending_ids[index]=''
          active=$((active - 1))
          continue
        fi
        pending_next_polls[index]=$(( $(date +%s) + poll_interval_seconds ))
      fi
      ((pending_next_polls[index] >= next_poll)) || next_poll=${pending_next_polls[index]}
      ((pending_deadlines[index] >= next_poll)) || next_poll=${pending_deadlines[index]}
    done
    [[ "$once" != true ]] || return 0
    ((active > 0)) || return 0
    remaining=$((next_poll - $(date +%s)))
    # Keep cancellation responsive, including while VT has queued all files.
    ((remaining <= poll_interval_seconds)) || remaining=$poll_interval_seconds
    if ((remaining > 0)); then sleep "$remaining"; fi
  done
}

write_report() {
  local completed_at
  completed_at="$(date -u +'%Y-%m-%dT%H:%M:%SZ')"
  printf '%s\n%s\n' "$scan_results" "$global_errors" | jq -s \
    --arg completed_at "$completed_at" \
    --argjson receiving_complete "$receiving_complete" \
    '
      .[0] as $files | (.[1] + (if $receiving_complete then [] else ["Final release packages have not all arrived."] end)) as $global_errors
      | ($files | map(.stats // {})) as $stats
      | ([ $stats[].malicious // 0 ] | add // 0) as $malicious
      | ([ $stats[].suspicious // 0 ] | add // 0) as $suspicious
      | ([ $stats[].undetected // 0 ] | add // 0) as $undetected
      | ([ $stats[].harmless // 0 ] | add // 0) as $harmless
      | ([ $files[] | select(.status == "error") ] | length) as $file_errors
      | {
          scanner: "VirusTotal",
          target: "Release packages (runtime, desktop and CLI)",
          api_version: "VirusTotal API v3",
          status: (if (($global_errors | length) + $file_errors) > 0 then "error" elif $malicious > 0 then "findings" elif $suspicious > 0 then "warning" else "clean" end),
          archive_count: ([ $files[] | select(.archive != null) ] | length),
          finding_count: ($malicious + $suspicious),
          malicious_count: $malicious,
          suspicious_count: $suspicious,
          counts: {
            error: (($global_errors | length) + $file_errors),
            warning: $suspicious,
            note: 0,
            other: 0
          },
          undetected_count: $undetected,
          harmless_count: $harmless,
          files: $files,
          findings: [ $files[].findings[]? ],
          errors: ($global_errors + [ $files[] | select(.status == "error") | .error ]),
          error: (if (($global_errors | length) + $file_errors) > 0 then (($global_errors + [ $files[] | select(.status == "error") | .error ]) | join(" ")) else null end),
          scan_completed_at: $completed_at,
          policy: {
            malicious_blocks_publication: ($malicious >= 2),
            malicious_blocking_threshold: 2,
            single_malicious_detection_is_advisory: true,
            suspicious_is_advisory: true
          }
        }
    ' >"$report_path.tmp"
  mv -f -- "$report_path.tmp" "$report_path"
}

receive_and_scan() {
  local artifact_deadline=$(( $(date +%s) + max_artifact_wait_seconds ))
  local next_receive=0 now inventory archive name
  local -A submitted=()
  # Building is a separate budget. Each submitted analysis still has 20 minutes.
  scan_deadline=$((artifact_deadline + max_scan_seconds))
  write_report
  while true; do
    now="$(date +%s)"
    if [[ "$receiving_complete" != true ]] && ((now >= next_receive)); then
      if ((now >= artifact_deadline)); then
        append_global_error 'Timed out waiting for the complete release package inventory.'
        break
      fi
      if ! inventory="$(python3 "$script_directory/receive_release_artifacts.py" --directory "$archive_directory" --state-directory "$temporary_directory/artifacts")"; then
        append_global_error "$(jq -r '.error // "Could not receive release packages."' <<<"$inventory")"
        break
      fi
      receiving_complete="$(jq -r '.complete' <<<"$inventory")"
      next_receive=$(( $(date +%s) + poll_interval_seconds ))
      if [[ "$receiving_complete" == true ]]; then
        scan_deadline=$(( $(date +%s) + max_scan_seconds ))
        printf 'All release packages received. Remaining shared scan budget: %s seconds.\n' "$max_scan_seconds"
      fi
      while IFS= read -r name; do
        [[ -n "$name" ]] || continue
        if [[ -z "${submitted[$name]:-}" ]]; then
          submitted[$name]=1
          append_scan_result "$(make_error_result "$name" '' 'Package has not been submitted yet.')"
          archive="$archive_directory/$name"
          if ! submit_archive "$archive"; then
            printf 'VirusTotal could not submit %s.\n' "$name" >&2
            if [[ "$api_http_status" == '429' ]]; then
              append_global_error "VirusTotal quota exhausted (HTTP 429): $api_error_message"
              break
            fi
          fi
        fi
      done < <(jq -r '.packages[]' <<<"$inventory")
      write_report
    fi
    [[ "$api_http_status" != '429' ]] || break
    poll_analyses true
    [[ "$api_http_status" != '429' ]] || break
    # Cleared array elements still contribute spaces when joined.
    if [[ "$receiving_complete" == true ]] && ! printf '%s\n' "${pending_ids[@]}" | grep -q '[^[:space:]]'; then break; fi
    if (( $(date +%s) >= scan_deadline )); then
      append_global_error 'The shared VirusTotal scan deadline was reached.'
      break
    fi
    sleep 5
  done
}

if ! command -v jq >/dev/null 2>&1; then
  printf 'jq is required to create the VirusTotal report.\n' >&2
  exit 1
fi

temporary_directory="$(mktemp -d)"
scan_deadline=$(( $(date +%s) + max_scan_seconds ))
if [[ -z "${VT_API_KEY:-}" ]]; then
  append_global_error 'The VT_API_KEY GitHub Actions secret is not configured.'
elif [[ "$receive_artifacts" == true ]]; then
  receive_and_scan
else
  shopt -s nullglob
  archives=("$archive_directory"/shroudforge-*.zip "$archive_directory"/{client,server}-shroudforge-*.zip)
  for package in "$archive_directory"/{desktop,cli}-shroudforge-*; do
    [[ "$package" == *.sha256 ]] && continue
    archives+=("$package")
  done
  if ((${#archives[@]} == 0)); then
    append_global_error "No ShroudForge release packages were found in '$archive_directory'."
  else
    printf 'VirusTotal: submitting %s packages, then polling their analyses together. Shared deadline: %s seconds.\n' "${#archives[@]}" "$max_scan_seconds"
    # Persist a fail-closed inventory before any network request, including files
    # that cannot be submitted before cancellation, quota exhaustion or timeout.
    for archive in "${archives[@]}"; do
      append_scan_result "$(make_error_result "$(basename -- "$archive")" '' 'Package has not been submitted yet.')"
    done
    for archive in "${archives[@]}"; do
      if (( $(date +%s) >= scan_deadline )); then
        append_global_error 'The shared VirusTotal scan deadline was reached during submission.'
        break
      fi
      if ! submit_archive "$archive"; then
        printf 'VirusTotal could not submit %s.\n' "$(basename -- "$archive")" >&2
        if [[ "$api_http_status" == '429' ]]; then
          append_global_error "VirusTotal quota exhausted (HTTP 429): $api_error_message"
          break
        fi
      fi
    done
    if [[ "$api_http_status" != '429' ]]; then poll_analyses; fi
  fi
fi

write_report
report_finalized=true

report_status="$(jq -r '.status' "$report_path")"
malicious_count="$(jq -r '.malicious_count' "$report_path")"
if [[ "$report_status" == 'error' ]] || ((malicious_count >= 2)); then
  exit 1
fi
