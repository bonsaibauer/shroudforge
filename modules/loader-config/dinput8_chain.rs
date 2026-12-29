//! The game-root dinput8-chain.ini dialect shared with other loaders.
use std::{fs, path::Path};

pub fn read(root: &Path, tool: &str) -> Result<Vec<Result<String, String>>, String> {
    let bytes = match fs::read(root.join("dinput8-chain.ini")) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("dinput8-chain.ini: {error}")),
    };
    parse_bytes(&bytes, tool)
}

pub fn parse_bytes(bytes: &[u8], tool: &str) -> Result<Vec<Result<String, String>>, String> {
    if bytes.len() > 256 * 1024 { return Err("Chain file exceeds 256 KiB".into()); }
    parse(&decode(bytes)?, tool)
}

pub fn is_kiln_proxy(bytes: &[u8]) -> bool { has_export(bytes, b"KilnProxyInfo") }

fn decode(bytes: &[u8]) -> Result<String, String> {
    if let Some(bytes) = bytes.strip_prefix(&[0xff, 0xfe]) {
        if bytes.len() % 2 != 0 { return Err("Invalid UTF-16LE chain file".into()); }
        return String::from_utf16(&bytes.chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect::<Vec<_>>())
            .map_err(|error| error.to_string());
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    if let Ok(text) = std::str::from_utf8(bytes) { return Ok(text.to_owned()); }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};
        let length = i32::try_from(bytes.len()).map_err(|_| "Chain file is too large")?;
        let count = unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), length, std::ptr::null_mut(), 0) };
        if count == 0 { return Err("Cannot decode ANSI chain file".into()); }
        let mut wide = vec![0u16; count as usize];
        if unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), length, wide.as_mut_ptr(), count) } == 0 {
            return Err("Cannot decode ANSI chain file".into());
        }
        return String::from_utf16(&wide).map_err(|error| error.to_string());
    }
    #[cfg(not(windows))]
    Err("Chain file must use UTF-8 or UTF-16LE".into())
}

fn value(line: &str) -> &str {
    let mut quoted = false;
    for (offset, character) in line.char_indices() {
        if character == '"' { quoted = !quoted; }
        if !quoted && offset > 0 && matches!(line.as_bytes()[offset - 1], b' ' | b'\t')
            && (character == ';' || character == '#' || line[offset..].starts_with("//")) {
            return line[..offset].trim();
        }
    }
    line.trim()
}

pub fn parse(text: &str, tool: &str) -> Result<Vec<Result<String, String>>, String> {
    let mut active = true;
    let mut entries = Vec::new();
    let mut count = 0;
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.is_empty() || line.starts_with([';', '#']) || line.starts_with("//") { continue; }
        let line = value(line);
        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim();
            active = section.eq_ignore_ascii_case("Chain") || section.eq_ignore_ascii_case(tool);
            continue;
        }
        if !active { continue; }
        let (raw, setting) = line.split_once('=').map_or((line, false), |(_, v)| (v.trim(), true));
        let raw = raw.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(raw);
        if setting && !raw.to_ascii_lowercase().ends_with(".dll") { continue; }
        if !raw.to_ascii_lowercase().ends_with(".dll") {
            entries.push(Err(format!("Non-DLL chain entry: {raw}")));
            continue;
        }
        if count == 256 {
            entries.push(Err("Chain entries after the limit of 256 were skipped".into()));
            break;
        }
        count += 1;
        let relative = raw.replace('\\', "/");
        entries.push(if relative.contains([':', '\0']) || relative.starts_with('/')
            || relative.split('/').any(|part| part == "..") {
            Err(format!("Unsafe or non-DLL chain entry: {raw}"))
        } else { Ok(relative) });
    }
    Ok(entries)
}

/// A fixed alias in the existing INI also survives missing files and rollback.
/// The release manifest continues to describe the original packaged artifact.
pub fn bootstrap_relative(root: &Path) -> &'static str {
    if fs::read(root.join("dinput8.dll")).ok().is_some_and(|bytes| has_export(&bytes, b"KilnProxyInfo")) {
        return "shroudforge-loader.dll";
    }
    for tool in ["ShroudForge", "Kiln"] {
        if read(root, tool).ok().is_some_and(|entries| entries.into_iter().any(|entry|
            entry.is_ok_and(|path| path.eq_ignore_ascii_case("shroudforge-loader.dll")))) {
            return "shroudforge-loader.dll";
        }
    }
    "dinput8.dll"
}

/// Edit only the ShroudForge alias, using the existing shared file as placement record.
pub fn set_bootstrap_entry(root: &Path, enabled: bool) -> Result<(), String> {
    use std::io::Write;
    let path = root.join("dinput8-chain.ini");
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error.to_string()),
    };
    if bytes.len() > 256 * 1024 { return Err("Chain file exceeds 256 KiB".into()); }
    let text = decode(&bytes)?;
    let newline = if text.contains("\r\n") || !text.contains('\n') { "\r\n" } else { "\n" };
    let mut own = true;
    let mut found = false;
    let mut output = String::new();
    for raw in text.split_inclusive('\n') {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            own = ["Chain", "Kiln"].iter().any(|name|
                line[1..line.len() - 1].trim().eq_ignore_ascii_case(name));
        }
        if own && parse(line, "ShroudForge")?.into_iter().any(|entry|
            entry.is_ok_and(|entry| entry.eq_ignore_ascii_case("shroudforge-loader.dll"))) {
            found = true;
            if !enabled { continue; }
        }
        output.push_str(raw);
    }
    if enabled && !found {
        if read(root, "ShroudForge")?.len() >= 256 {
            return Err("Chain file already contains 256 entries".into());
        }
        if !output.is_empty() && !output.ends_with('\n') { output.push_str(newline); }
        output.push_str(&format!("[Chain]{newline}shroudforge-loader.dll{newline}"));
    }
    if output == text { return Ok(()); }
    let encoded = if bytes.starts_with(&[0xff, 0xfe]) {
        vec![0xff, 0xfe].into_iter().chain(output.encode_utf16().flat_map(u16::to_le_bytes)).collect()
    } else if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        [b"\xef\xbb\xbf".as_slice(), output.as_bytes()].concat()
    } else if std::str::from_utf8(&bytes).is_ok() { output.into_bytes() }
    else {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Globalization::{CP_ACP, WC_NO_BEST_FIT_CHARS, WideCharToMultiByte};
            let wide: Vec<u16> = output.encode_utf16().collect();
            let length = i32::try_from(wide.len()).map_err(|_| "Chain file is too large")?;
            let mut used_default = 0;
            let count = unsafe { WideCharToMultiByte(CP_ACP, WC_NO_BEST_FIT_CHARS, wide.as_ptr(), length,
                std::ptr::null_mut(), 0, std::ptr::null(), &mut used_default) };
            if count == 0 || used_default != 0 { return Err("Cannot preserve chain file ANSI encoding".into()); }
            let mut result = vec![0u8; count as usize];
            if unsafe { WideCharToMultiByte(CP_ACP, WC_NO_BEST_FIT_CHARS, wide.as_ptr(), length,
                result.as_mut_ptr(), count, std::ptr::null(), &mut used_default) } == 0 || used_default != 0 {
                return Err("Cannot preserve chain file ANSI encoding".into());
            }
            result
        }
        #[cfg(not(windows))]
        return Err("Cannot preserve chain file ANSI encoding on this system".into());
    };
    if encoded.len() > 256 * 1024 { return Err("Chain file exceeds 256 KiB".into()); }
    let mut temporary = tempfile::NamedTempFile::new_in(root).map_err(|error| error.to_string())?;
    temporary.write_all(&encoded).map_err(|error| error.to_string())?;
    temporary.as_file().sync_all().map_err(|error| error.to_string())?;
    temporary.persist(path).map_err(|error| error.to_string())?;
    Ok(())
}

/// Inspect the file without executing DllMain or resolving dependencies.
pub fn is_bootstrap(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else { return false; };
    has_export(&bytes, b"ShroudforgeStop") && has_export(&bytes, b"KfcRuntimeAbi")
}

fn has_export(bytes: &[u8], wanted: &[u8]) -> bool {
    let inspect = || -> Option<bool> {
        let word = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at.checked_add(2)?)?.try_into().ok()?));
        let dword = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?));
        if bytes.get(..2)? != b"MZ" { return None; }
        let nt = dword(0x3c)? as usize;
        if bytes.get(nt..nt.checked_add(4)?)? != b"PE\0\0" || word(nt.checked_add(4)?)? != 0x8664
            || word(nt.checked_add(22)?)? & 0x2000 == 0 { return None; }
        let optional = nt.checked_add(24)?;
        let size = word(nt.checked_add(20)?)? as usize;
        if size < 120 || word(optional)? != 0x20b { return None; }
        bytes.get(optional..optional.checked_add(size)?)?;
        let sections = optional.checked_add(size)?;
        let count = word(nt.checked_add(6)?)? as usize;
        bytes.get(sections..sections.checked_add(count.checked_mul(40)?)?)?;
        let offset = |rva: u32| -> Option<usize> {
            for index in 0..count {
                let section = sections + index * 40;
                let start = dword(section + 12)?;
                let length = dword(section + 16)?;
                if rva >= start && rva - start < length {
                    return (dword(section + 20)? as usize).checked_add((rva - start) as usize);
                }
            }
            None
        };
        let exports = offset(dword(optional + 112)?)?;
        let names = dword(exports.checked_add(24)?)? as usize;
        if names > 65536 { return None; }
        let table = offset(dword(exports.checked_add(32)?)?)?;
        for index in 0..names {
            let name = offset(dword(table.checked_add(index.checked_mul(4)?)?)?)?;
            if bytes.get(name..name.checked_add(wanted.len().checked_add(1)?)?)
                .is_some_and(|text| text[..wanted.len()] == *wanted && text[wanted.len()] == 0) {
                return Some(true);
            }
        }
        Some(false)
    };
    inspect().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bootstrap_identity_uses_exports_and_selects_the_alias_beside_kiln() {
        fn image(names: &[&str]) -> Vec<u8> {
            let mut bytes = vec![0u8; 2048];
            fn word(b: &mut [u8], at: usize, value: u16) { b[at..at + 2].copy_from_slice(&value.to_le_bytes()); }
            fn dword(b: &mut [u8], at: usize, value: u32) { b[at..at + 4].copy_from_slice(&value.to_le_bytes()); }
            bytes[..2].copy_from_slice(b"MZ");
            dword(&mut bytes, 0x3c, 0x80);
            bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
            word(&mut bytes, 0x84, 0x8664);
            word(&mut bytes, 0x86, 1);
            word(&mut bytes, 0x94, 240);
            word(&mut bytes, 0x96, 0x2000);
            word(&mut bytes, 0x98, 0x20b);
            dword(&mut bytes, 0x108, 0x1000);
            dword(&mut bytes, 0x194, 0x1000);
            dword(&mut bytes, 0x198, 1024);
            dword(&mut bytes, 0x19c, 0x200);
            dword(&mut bytes, 0x218, names.len() as u32);
            dword(&mut bytes, 0x220, 0x1040);
            let mut next = 0x280;
            for (index, name) in names.iter().enumerate() {
                dword(&mut bytes, 0x240 + index * 4, (0x1000 + next - 0x200) as u32);
                bytes[next..next + name.len()].copy_from_slice(name.as_bytes());
                next += name.len() + 1;
            }
            bytes
        }
        let root = tempfile::tempdir().unwrap();
        let kiln = image(&["KilnProxyInfo", "DirectInput8Create"]);
        assert!(is_kiln_proxy(&kiln));
        fs::write(root.path().join("dinput8.dll"), kiln).unwrap();
        assert_eq!(bootstrap_relative(root.path()), "shroudforge-loader.dll");
        set_bootstrap_entry(root.path(), true).unwrap();
        assert_eq!(decode(&fs::read(root.path().join("dinput8-chain.ini")).unwrap()).unwrap(),
            "[Chain]\r\nshroudforge-loader.dll\r\n");
        let path = root.path().join("shroudforge-loader.dll");
        fs::write(&path, image(&["ShroudforgeStop", "KfcRuntimeAbi"])).unwrap();
        assert!(is_bootstrap(&path));
        fs::write(&path, b"MZ ShroudforgeStop KfcRuntimeAbi").unwrap();
        assert!(!is_bootstrap(&path));
        assert!(!is_kiln_proxy(b"MZ KilnProxyInfo"));
    }

    #[test]
    fn bootstrap_alias_survives_missing_file_and_ini_edits_keep_encoding() {
        let root = tempfile::tempdir().unwrap();
        let original = "[Other]\r\nsetting=keep\r\n[Kiln]\r\nshroudforge-loader.dll\r\n";
        let bytes: Vec<u8> = vec![0xff, 0xfe].into_iter()
            .chain(original.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        fs::write(root.path().join("dinput8-chain.ini"), &bytes).unwrap();
        assert_eq!(bootstrap_relative(root.path()), "shroudforge-loader.dll");
        set_bootstrap_entry(root.path(), true).unwrap();
        assert_eq!(fs::read(root.path().join("dinput8-chain.ini")).unwrap(), bytes);
        set_bootstrap_entry(root.path(), false).unwrap();
        let remaining = fs::read(root.path().join("dinput8-chain.ini")).unwrap();
        assert!(remaining.starts_with(&[0xff, 0xfe]));
        assert_eq!(decode(&remaining).unwrap(), "[Other]\r\nsetting=keep\r\n[Kiln]\r\n");
    }

    #[test]
    fn shared_and_own_sections_preserve_order_and_settings_are_ignored() {
        let entries = parse("first.dll\n[Other]\nno.dll\n[Chain]\na = \"with space.dll\" ; comment\n[ShroudForge]\nother\\loader.dll // comment\nenabled = true\n[Kiln]\nno.dll", "ShroudForge").unwrap();
        assert_eq!(entries, vec![Ok("first.dll".into()), Ok("with space.dll".into()), Ok("other/loader.dll".into())]);
    }
    #[test]
    fn unsafe_paths_and_overflow_are_reported() {
        for path in ["../bad.dll", "C:/bad.dll", "key=//host/bad.dll", "/bad.dll", "a/../bad.dll", "readme.txt"] {
            assert!(parse(path, "ShroudForge").unwrap()[0].is_err());
        }
        assert_eq!(parse(&"a.dll\n".repeat(258), "ShroudForge").unwrap().len(), 257);
    }
    #[test]
    fn utf16_and_bom_are_decoded() {
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend("[Chain]\nümlaut.dll".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(read_text(&bytes), "[Chain]\nümlaut.dll");
        assert_eq!(read_text(b"\xef\xbb\xbf[Chain]"), "[Chain]");
    }
    fn read_text(bytes: &[u8]) -> String { decode(bytes).unwrap() }
}
