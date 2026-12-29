use std::net::IpAddr;

pub fn is_allowed_external_url(url: &str) -> bool {
    url.starts_with("https://")
        || url == "mailto:support@shroudedit.com"
        || is_steam_server_link(url)
}

fn is_steam_server_link(url: &str) -> bool {
    let Some(endpoint) = url.strip_prefix("steam://connect/") else {
        return false;
    };
    let Some((encoded_address, port)) = endpoint.rsplit_once(':') else {
        return false;
    };
    if !port.parse::<u16>().is_ok_and(|port| port > 0) {
        return false;
    }

    let Some(address) = decode_steam_address(encoded_address) else {
        return false;
    };
    is_ip_address(&address) || is_dns_name(&address)
}

fn decode_steam_address(encoded: &str) -> Option<String> {
    let bytes = encoded.as_bytes();
    let mut address = String::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len()
                || !bytes[index + 1].eq_ignore_ascii_case(&b'3')
                || !bytes[index + 2].eq_ignore_ascii_case(&b'a')
            {
                return None;
            }
            address.push(':');
            index += 3;
            continue;
        }

        let byte = bytes[index];
        if !byte.is_ascii_alphanumeric() && byte != b'.' && byte != b'-' {
            return None;
        }
        address.push(byte as char);
        index += 1;
    }
    Some(address)
}

fn is_ip_address(address: &str) -> bool {
    address.parse::<IpAddr>().is_ok()
}

fn is_dns_name(address: &str) -> bool {
    if address.is_empty() || address.len() > 253 {
        return false;
    }
    address.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label.as_bytes()[0].is_ascii_alphanumeric()
            && label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}
