//! The Rust port of `apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts`.


fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\x0B' | '\x0C' | '\r' | ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

fn trim_js(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

fn is_ascii_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_unsafe_windows_unc_path(value: &str) -> bool {
    let rest = value
        .strip_prefix("//")
        .or_else(|| value.strip_prefix(r"\\"));
    matches!(rest.and_then(|s| s.chars().next()), Some(c) if c != '/' && c != '\\')
}

fn matches_option_pattern(s: &str) -> bool {
    matches!(
        s.strip_prefix('-').and_then(|rest| rest.as_bytes().first()),
        Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-')
    )
}

fn matches_flag_or_eq(arg: &str, flag: &str) -> bool {
    arg == flag
        || arg
            .strip_prefix(flag)
            .is_some_and(|rest| rest.starts_with('='))
}

fn is_sed_safe_flag(flag: &str) -> bool {
    matches!(
        flag,
        "-n" | "--quiet"
            | "--silent"
            | "-E"
            | "-r"
            | "--regexp-extended"
            | "--posix"
            | "-z"
            | "--zero-terminated"
    )
}

fn is_sed_pos_int(s: &str) -> bool {
    let mut bytes = s.bytes();
    matches!(bytes.next(), Some(b'1'..=b'9')) && bytes.all(|b| b.is_ascii_digit())
}

fn is_sed_print_command(s: &str) -> bool {
    let Some(addr) = s.strip_suffix('p') else {
        return false;
    };
    if addr.is_empty() {
        return true;
    }
    match addr.split_once(',') {
        Some((a, b)) => is_sed_pos_int(a) && is_sed_pos_int(b),
        None => is_sed_pos_int(addr),
    }
}

fn is_sed_sub_flags(s: &str) -> bool {
    let mut saw_digit = false;
    for b in s.bytes() {
        if matches!(b, b'g' | b'p' | b'i' | b'm' | b'I' | b'M') {
            continue;
        }
        if matches!(b, b'1'..=b'9') && !saw_digit {
            saw_digit = true;
            continue;
        }
        return false;
    }
    true
}

fn is_readonly_sed_substitution(script: &str) -> bool {
    let Some(rest) = script.strip_prefix("s/") else {
        return false;
    };
    if script.contains(';') {
        return false;
    }
    let bytes = rest.as_bytes();
    let mut delimiters = 0usize;
    let mut last_delimiter = None;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 1;
                let Some(&escaped) = bytes.get(i) else {
                    return false;
                };
                if !matches!(
                    escaped,
                    b'/' | b'\\' | b'&' | b'1'
                        ..=b'9'
                            | b'.'
                            | b'^'
                            | b'$'
                            | b'*'
                            | b'+'
                            | b'?'
                            | b'('
                            | b')'
                            | b'['
                            | b']'
                            | b'{'
                            | b'}'
                            | b'|'
                ) {
                    return false;
                }
            }
            b'/' => {
                delimiters += 1;
                last_delimiter = Some(i);
            }
            _ => {}
        }
        i += 1;
    }
    delimiters == 2 && last_delimiter.is_some_and(|pos| is_sed_sub_flags(&rest[pos + 1..]))
}

/// Port of `isSedInPlaceOption` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:13`).
pub fn is_sed_in_place_option(word: String) -> Result<bool, String> {
    Ok(word.starts_with("-i") || word == "--in-place" || word.starts_with("--in-place="))
}

/// Port of `sedCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:17`).
pub fn sed_command_is_dangerous(_command_text: String, args: Vec<String>) -> Result<bool, String> {
    let mut index = 0;
    let mut quiet = false;
    let mut zero_terminated = false;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--" {
            index += 1;
            break;
        }
        if !arg.starts_with('-') {
            break;
        }
        if arg.starts_with("--") {
            if !is_sed_safe_flag(arg) {
                return Ok(true);
            }
            quiet |= matches!(arg.as_str(), "--quiet" | "--silent");
            zero_terminated |= arg == "--zero-terminated";
        } else {
            let short = &arg[1..];
            if short.is_empty() {
                return Ok(true);
            }
            for c in short.chars() {
                if !matches!(c, 'n' | 'E' | 'r' | 'z') {
                    return Ok(true);
                }
                quiet |= c == 'n';
                zero_terminated |= c == 'z';
            }
        }
        index += 1;
    }

    let Some(script) = args.get(index) else {
        return Ok(true);
    };
    if script.is_empty()
        || script
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        return Ok(true);
    }
    let files = &args[index + 1..];
    if files
        .iter()
        .any(|file| file.starts_with('-') && file != "-")
    {
        return Ok(true);
    }
    if quiet
        && script
            .split(';')
            .all(|command| is_sed_print_command(trim_js(command)))
    {
        return Ok(false);
    }
    Ok(quiet || zero_terminated || !files.is_empty() || !is_readonly_sed_substitution(script))
}

fn is_jq_dangerous_option(word: &str) -> bool {
    word.starts_with("-f")
        || word.starts_with("-L")
        || matches_flag_or_eq(word, "--argfile")
        || matches_flag_or_eq(word, "--from-file")
        || matches_flag_or_eq(word, "--library-path")
        || matches_flag_or_eq(word, "--rawfile")
        || matches_flag_or_eq(word, "--run-tests")
        || matches_flag_or_eq(word, "--slurpfile")
}

fn jq_filter_is_dangerous(filter: &str) -> bool {
    let bytes = filter.as_bytes();
    if filter.match_indices("$ENV").any(|(pos, _)| {
        let end = pos + 4;
        end == bytes.len() || !is_ascii_word(bytes[end])
    }) {
        return true;
    }
    if filter.match_indices("env").any(|(pos, _)| {
        let prev_ok =
            pos == 0 || !(is_ascii_word(bytes[pos - 1]) || matches!(bytes[pos - 1], b'$' | b'.'));
        let end = pos + 3;
        let next_ok = end == bytes.len() || !is_ascii_word(bytes[end]);
        prev_ok && next_ok
    }) {
        return true;
    }
    for kw in ["include", "import"] {
        if filter.match_indices(kw).any(|(pos, _)| {
            let prev_ok = pos == 0 || !is_ascii_word(bytes[pos - 1]);
            let end = pos + kw.len();
            let next_ok = end == bytes.len() || !is_ascii_word(bytes[end]);
            prev_ok && next_ok
        }) {
            return true;
        }
    }
    false
}

/// Port of `jqCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:68`).
pub fn jq_command_is_dangerous(_command_text: String, args: Vec<String>) -> Result<bool, String> {
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        index += 1;
        if arg.is_empty() {
            continue;
        }
        if is_jq_dangerous_option(arg) {
            return Ok(true);
        }
        if arg == "--" {
            let next = args.get(index).map_or("", String::as_str);
            return Ok(jq_filter_is_dangerous(next));
        }
        if arg == "--indent" {
            index += 1;
            continue;
        }
        if arg.starts_with('-') {
            continue;
        }
        return Ok(jq_filter_is_dangerous(arg));
    }
    Ok(false)
}

/// Port of `dateCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:113`).
pub fn date_command_is_dangerous(_command_text: String, args: Vec<String>) -> Result<bool, String> {
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg.starts_with("--") && arg.contains('=') {
            index += 1;
            continue;
        }
        if arg.starts_with('-') {
            let takes_value = matches!(
                arg.as_str(),
                "-d" | "--date" | "-r" | "--reference" | "--rfc-3339"
            );
            index += if takes_value { 2 } else { 1 };
            continue;
        }
        if !arg.starts_with('+') {
            return Ok(true);
        }
        index += 1;
    }
    Ok(false)
}

/// Port of `psCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:131`).
pub fn ps_command_is_dangerous(_command_text: String, args: Vec<String>) -> Result<bool, String> {
    Ok(args.iter().any(|arg| {
        !arg.starts_with('-')
            && arg.bytes().all(|b| b.is_ascii_alphabetic())
            && arg.bytes().any(|b| b == b'e')
    }))
}

/// Port of `pyrightCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:135`).
pub fn pyright_command_is_dangerous(
    _command_text: String,
    args: Vec<String>,
) -> Result<bool, String> {
    Ok(args.iter().any(|arg| arg == "--watch" || arg == "-w"))
}

/// Port of `manCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:139`).
pub fn man_command_is_dangerous(_command_text: String, args: Vec<String>) -> Result<bool, String> {
    let mut is_apropos = false;
    let mut after_double_dash = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        index += 1;
        if !after_double_dash && arg == "--" {
            after_double_dash = true;
            continue;
        }
        if !after_double_dash && arg.starts_with('-') && arg != "-" {
            if matches!(arg.as_str(), "-k" | "-f" | "--apropos" | "--whatis") {
                is_apropos = true;
            }
            if matches!(arg.as_str(), "-S" | "-s") {
                index += 1;
            }
            continue;
        }
        after_double_dash = true;
        if arg.contains('/') {
            return Ok(!is_apropos);
        }
    }
    Ok(false)
}

fn lsof_host_has_alpha(s: &str) -> bool {
    let Some((_, after_at)) = s.split_once('@') else {
        return false;
    };
    let host = after_at.split(':').next().unwrap_or("");
    host.bytes().any(|b| b.is_ascii_alphabetic())
}

fn lsof_matches_inline_i_at(arg: &str) -> bool {
    let Some(rest) = arg.strip_prefix('-') else {
        return false;
    };
    let alpha_len = rest.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
    let (letters, tail) = rest.split_at(alpha_len);
    if !letters.bytes().any(|b| b == b'i') {
        return false;
    }
    tail.split_once('@')
        .is_some_and(|(before_at, _)| !before_at.chars().any(is_js_whitespace))
}

/// Port of `lsofCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:161`).
pub fn lsof_command_is_dangerous(_command_text: String, args: Vec<String>) -> Result<bool, String> {
    for (index, arg) in args.iter().enumerate() {
        if arg.starts_with("+m") {
            return Ok(true);
        }
        if lsof_matches_inline_i_at(arg) && lsof_host_has_alpha(arg) {
            return Ok(true);
        }
        let ends_with_i = arg
            .strip_prefix('-')
            .and_then(|s| s.strip_suffix('i'))
            .is_some_and(|mid| mid.bytes().all(|b| b.is_ascii_alphabetic()));
        if ends_with_i
            && args
                .get(index + 1)
                .is_some_and(|next| lsof_host_has_alpha(next))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn is_tput_dangerous_capability(cap: &str) -> bool {
    matches!(
        cap,
        "clear"
            | "flash"
            | "if"
            | "init"
            | "iprog"
            | "is1"
            | "is2"
            | "is3"
            | "mc0"
            | "mc4"
            | "mc5"
            | "mc5i"
            | "mc5p"
            | "pfkey"
            | "pfloc"
            | "pfx"
            | "pfxl"
            | "reset"
            | "rf"
            | "rmcup"
            | "rs1"
            | "rs2"
            | "rs3"
            | "smcup"
    )
}

/// Port of `tputCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:207`).
pub fn tput_command_is_dangerous(_command_text: String, args: Vec<String>) -> Result<bool, String> {
    let mut after_double_dash = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--" {
            after_double_dash = true;
            index += 1;
            continue;
        }
        if !after_double_dash && arg.starts_with('-') {
            if !arg.starts_with("--") && arg.contains('S') {
                return Ok(true);
            }
            index += if arg == "-T" { 2 } else { 1 };
            continue;
        }
        if is_tput_dangerous_capability(arg) {
            return Ok(true);
        }
        index += 1;
    }
    Ok(false)
}

/// Port of `ssCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:228`).
pub fn ss_command_is_dangerous(_command_text: String, args: Vec<String>) -> Result<bool, String> {
    let mut positional = Vec::new();
    let mut after_double_dash = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        index += 1;
        if !after_double_dash && arg == "--" {
            after_double_dash = true;
            continue;
        }
        if !after_double_dash && arg.starts_with('-') {
            if matches!(
                arg.as_str(),
                "-f" | "--family" | "-A" | "--query" | "--socket"
            ) {
                index += 1;
            }
            continue;
        }
        positional.push(arg.as_str());
    }

    let is_sep = |c: char| {
        is_js_whitespace(c) || matches!(c, '(' | ')' | '=' | '!' | '<' | '>' | '&' | '|' | ',')
    };
    let mut skip_value = false;
    for token in positional
        .into_iter()
        .flat_map(|s| s.split(is_sep).filter(|t| !t.is_empty()))
    {
        if skip_value {
            skip_value = false;
            continue;
        }
        if matches!(
            token,
            "dst"
                | "src"
                | "dport"
                | "sport"
                | "and"
                | "or"
                | "not"
                | "eq"
                | "ne"
                | "ge"
                | "le"
                | "gt"
                | "lt"
                | "autobound"
                | "state"
                | "exclude"
                | "dev"
                | "fwmark"
                | "cgroup"
        ) {
            skip_value = matches!(
                token,
                "state" | "exclude" | "dport" | "sport" | "dev" | "fwmark" | "cgroup"
            );
            continue;
        }
        let has_g_to_z = token
            .bytes()
            .any(|b| matches!(b, b'g'..=b'z' | b'G'..=b'Z'));
        let has_hex_alpha = token
            .bytes()
            .any(|b| matches!(b, b'a'..=b'f' | b'A'..=b'F'));
        if has_g_to_z || (has_hex_alpha && (token.contains('.') || !token.contains(':'))) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn is_test_safe_number(s: &str) -> bool {
    let s = s.strip_prefix('-').unwrap_or(s);
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    if let Some((base, digits)) = s.split_once('#') {
        return !base.is_empty()
            && base.bytes().all(|b| b.is_ascii_digit())
            && !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_alphanumeric());
    }
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Port of `testCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:274`).
pub fn test_command_is_dangerous(_command_text: String, args: Vec<String>) -> Result<bool, String> {
    if args
        .iter()
        .any(|arg| matches!(arg.as_str(), "-v" | "-R" | "-a" | "-o") || arg.contains('['))
    {
        return Ok(true);
    }
    for (index, arg) in args.iter().enumerate() {
        if matches!(arg.as_str(), "-eq" | "-ne" | "-lt" | "-le" | "-gt" | "-ge") {
            let prev = index.checked_sub(1).and_then(|i| args.get(i));
            let next = args.get(index + 1);
            if prev.is_some_and(|v| !is_test_safe_number(v))
                || next.is_some_and(|v| !is_test_safe_number(v))
            {
                return Ok(true);
            }
        }
        if arg == "-t" && args.get(index + 1).is_some_and(|v| !is_test_safe_number(v)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Port of `xargsCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:308`).
pub fn xargs_command_is_dangerous(
    _command_text: String,
    args: Vec<String>,
) -> Result<bool, String> {
    let mut index = 0;
    while index < args.len() {
        let mut arg = args[index].as_str();
        index += 1;
        if arg.is_empty() {
            continue;
        }
        if arg == "--" && index < args.len() {
            arg = args[index].as_str();
            index += 1;
        }
        if arg.starts_with('-') && arg != "-" {
            if matches!(arg, "-I" | "-n" | "-P" | "-L" | "-s" | "-E" | "-d") {
                index += 1;
            }
            continue;
        }
        return Ok(!matches!(
            arg,
            "echo" | "printf" | "wc" | "grep" | "egrep" | "fgrep" | "head" | "tail"
        ));
    }
    Ok(false)
}

/// Port of `ghCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:325`).
pub fn gh_command_is_dangerous(_command_text: String, args: Vec<String>) -> Result<bool, String> {
    for arg in &args {
        if arg.is_empty() {
            continue;
        }
        let value = if arg.starts_with('-') {
            let Some((_, rhs)) = arg.split_once('=') else {
                continue;
            };
            if rhs.is_empty() {
                continue;
            }
            rhs
        } else {
            arg.as_str()
        };
        if value.contains("://") || value.contains('@') {
            return Ok(true);
        }
        if value.bytes().filter(|&b| b == b'/').count() >= 2 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Port of `dockerCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:356`).
pub fn docker_command_is_dangerous(
    _command_text: String,
    args: Vec<String>,
) -> Result<bool, String> {
    has_dangerous_docker_option(args)
}

/// Port of `hasDangerousDockerOption` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:360`).
pub fn has_dangerous_docker_option(args: Vec<String>) -> Result<bool, String> {
    const LONG_FLAGS: [&str; 6] = [
        "--config",
        "--context",
        "--host",
        "--tlscacert",
        "--tlscert",
        "--tlskey",
    ];
    Ok(args.iter().any(|arg| {
        if arg.starts_with("-H")
            || arg.starts_with("-c")
            || LONG_FLAGS.iter().any(|flag| matches_flag_or_eq(arg, flag))
        {
            return true;
        }
        if let Some(rest) = arg.strip_prefix('-') {
            let short_len = rest.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
            if short_len >= 2
                && rest.as_bytes()[..short_len]
                    .iter()
                    .any(|&b| b == b'H' || b == b'c')
            {
                return true;
            }
        }
        false
    }))
}

fn info_zip_option_word_ok(arg: &str, allowed: &[u8]) -> bool {
    let Some(rest) = arg.strip_prefix('-') else {
        return true;
    };
    if rest.is_empty() {
        return false;
    }
    match rest.bytes().find(|b| !allowed.contains(b)) {
        None => true,
        Some(b) => b == b'I' || b == b'O',
    }
}

/// Port of `zipinfoCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:394`).
pub fn zipinfo_command_is_dangerous(
    _command_text: String,
    args: Vec<String>,
) -> Result<bool, String> {
    Ok(args
        .iter()
        .any(|arg| !info_zip_option_word_ok(arg, b"12CThlmstvz")))
}

/// Port of `unzipCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:398`).
pub fn unzip_command_is_dangerous(
    _command_text: String,
    args: Vec<String>,
) -> Result<bool, String> {
    if args
        .iter()
        .any(|arg| !info_zip_option_word_ok(arg, b"Clqtv"))
    {
        return Ok(true);
    }
    let mut has_list_mode = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        index += 1;
        if !arg.starts_with('-') || arg.len() < 2 {
            continue;
        }
        let bytes = arg.as_bytes();
        for (offset, &b) in bytes.iter().enumerate().skip(1) {
            if b == b'I' || b == b'O' {
                if offset == bytes.len() - 1 {
                    index += 1;
                }
                break;
            }
            if matches!(b, b'l' | b't' | b'v') {
                has_list_mode = true;
            }
        }
    }
    Ok(!has_list_mode)
}

/// Port of `findstrCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:419`).
pub fn findstr_command_is_dangerous(
    _command_text: String,
    args: Vec<String>,
) -> Result<bool, String> {
    Ok(args.iter().any(|arg| {
        let bytes = arg.as_bytes();
        if bytes.len() < 3
            || bytes[0] != b'/'
            || !matches!(bytes[1], b'd' | b'D' | b'f' | b'F' | b'g' | b'G')
            || bytes[2] != b':'
        {
            return false;
        }
        arg[3..].split(';').any(is_unsafe_windows_unc_path)
    }))
}

/// Port of `whereCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:428`).
pub fn where_command_is_dangerous(
    _command_text: String,
    args: Vec<String>,
) -> Result<bool, String> {
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        index += 1;
        if !arg.starts_with('/') {
            continue;
        }
        if arg.eq_ignore_ascii_case("/r") {
            index += 1;
            continue;
        }
        if !matches!(
            arg.as_bytes(),
            [b'/', b'f' | b'F' | b'q' | b'Q' | b't' | b'T' | b'?']
        ) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Port of `xxdCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:454`).
pub fn xxd_command_is_dangerous(_command_text: String, args: Vec<String>) -> Result<bool, String> {
    let mut positionals = 0usize;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        index += 1;
        if positionals > 0 {
            return Ok(true);
        }
        if arg == "--" {
            return Ok(args.len() - index > 1);
        }
        if arg.starts_with('-') && arg != "-" {
            if !matches_option_pattern(arg) {
                return Ok(true);
            }
            if matches!(
                arg.as_str(),
                "-c" | "-cols" | "-g" | "-groupsize" | "-l" | "-len" | "-o" | "-s" | "-seek"
            ) {
                index += 1;
            }
            continue;
        }
        positionals += 1;
    }
    Ok(false)
}

/// Port of `uniqCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:482`).
pub fn uniq_command_is_dangerous(_command_text: String, args: Vec<String>) -> Result<bool, String> {
    let mut positionals = 0usize;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        index += 1;
        if positionals > 0 {
            return Ok(true);
        }
        if arg == "--" {
            return Ok(args.len() - index > 1);
        }
        if arg.starts_with('-') && arg != "-" {
            if !matches_option_pattern(arg) {
                return Ok(true);
            }
            if matches!(
                arg.as_str(),
                "-f" | "-s" | "-w" | "--skip-fields" | "--skip-chars" | "--check-chars"
            ) {
                let Some(value) = args.get(index) else {
                    return Ok(true);
                };
                if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Ok(true);
                }
                index += 1;
            }
            continue;
        }
        positionals += 1;
    }
    Ok(false)
}

#[derive(Default)]
struct TarListState {
    has_archive: bool,
    has_colon_archive: bool,
    force_local: bool,
    list: bool,
}

fn is_tar_no_value_long_flag(flag: &str) -> bool {
    matches!(
        flag,
        "--bzip2"
            | "--force-local"
            | "--full-time"
            | "--gunzip"
            | "--gzip"
            | "--list"
            | "--no-wildcards"
            | "--numeric-owner"
            | "--ungzip"
            | "--utc"
            | "--verbose"
            | "--wildcards"
            | "--xz"
            | "--zstd"
    )
}

fn accept_tar_archive(state: &mut TarListState, value: Option<&str>) -> bool {
    let Some(value) = value else {
        return false;
    };
    if value.is_empty() || (value.starts_with('-') && value != "-") {
        return false;
    }
    if is_unsafe_windows_unc_path(value) {
        return false;
    }
    state.has_archive = true;
    if value.contains(':') {
        state.has_colon_archive = true;
    }
    true
}

/// Port of `tarCommandIsDangerous` (`apps/zcode-cli/packages/core/src/tool/handlers/bash-readonly-policy-callbacks.ts:532`).
pub fn tar_command_is_dangerous(_command_text: String, args: Vec<String>) -> Result<bool, String> {
    if args.len() == 1 && matches!(args[0].as_str(), "--version" | "--help") {
        return Ok(false);
    }
    let mut state = TarListState::default();
    let mut index = 0;
    if let Some(first) = args.first()
        && !first.is_empty()
        && first.bytes().all(|b| b.is_ascii_alphabetic())
    {
        index = 1;
        for b in first.bytes() {
            if matches!(b, b'J' | b'j' | b't' | b'v' | b'z') {
                if b == b't' {
                    state.list = true;
                }
                continue;
            }
            if b != b'f' || !accept_tar_archive(&mut state, args.get(index).map(String::as_str)) {
                return Ok(true);
            }
            index += 1;
        }
    }
    while index < args.len() {
        let arg = &args[index];
        index += 1;
        if arg == "--" {
            break;
        }
        if arg.starts_with("--") {
            if let Some((name, value)) = arg.split_once('=') {
                if !matches!(name, "--exclude" | "--file") {
                    return Ok(true);
                }
                if name == "--file" && !accept_tar_archive(&mut state, Some(value)) {
                    return Ok(true);
                }
            } else if is_tar_no_value_long_flag(arg) {
                if arg == "--list" {
                    state.list = true;
                } else if arg == "--force-local" {
                    state.force_local = true;
                }
            } else if matches!(arg.as_str(), "--exclude" | "--file") {
                let Some(value) = args.get(index) else {
                    return Ok(true);
                };
                index += 1;
                if arg == "--file" && !accept_tar_archive(&mut state, Some(value)) {
                    return Ok(true);
                }
            } else {
                return Ok(true);
            }
            continue;
        }
        if !arg.starts_with('-') || arg.len() < 2 {
            continue;
        }
        for (offset, b) in arg.bytes().enumerate().skip(1) {
            if matches!(b, b'J' | b'j' | b't' | b'v' | b'z') {
                if b == b't' {
                    state.list = true;
                }
                continue;
            }
            if b != b'f' {
                return Ok(true);
            }
            let attached = &arg[offset + 1..];
            let archive = if attached.is_empty() {
                let val = args.get(index).map(String::as_str);
                index += 1;
                val
            } else {
                Some(attached)
            };
            if !accept_tar_archive(&mut state, archive) {
                return Ok(true);
            }
            break;
        }
    }
    if !state.list || !state.has_archive {
        return Ok(true);
    }
    Ok(state.has_colon_archive && !state.force_local)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn vec_s(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn sed_checks() {
        assert_eq!(is_sed_in_place_option("-i".into()), Ok(true));
        assert_eq!(is_sed_in_place_option("--in-place".into()), Ok(true));
        assert_eq!(is_sed_in_place_option("--in-place=.bak".into()), Ok(true));
        assert_eq!(is_sed_in_place_option("-n".into()), Ok(false));

        assert_eq!(
            sed_command_is_dangerous("".into(), vec_s(&["-n", "1,10p", "a.txt"])),
            Ok(false)
        );
        assert_eq!(
            sed_command_is_dangerous("".into(), vec_s(&["-n", "--", "1p; 2,5p"])),
            Ok(false)
        );
        assert_eq!(
            sed_command_is_dangerous("".into(), vec_s(&["-n", "1p", "-e", "2p"])),
            Ok(true)
        );
        assert_eq!(
            sed_command_is_dangerous("".into(), vec_s(&["s/foo\\/bar/baz\\\\&\\1/gpimIM2"])),
            Ok(false)
        );
        assert_eq!(
            sed_command_is_dangerous("".into(), vec_s(&["s/foo/bar/12"])),
            Ok(true)
        );
        assert_eq!(
            sed_command_is_dangerous("".into(), vec_s(&["s/foo/bar/w out"])),
            Ok(true)
        );
        assert_eq!(
            sed_command_is_dangerous("".into(), vec_s(&["-z", "s/a/b/g"])),
            Ok(true)
        );
        assert_eq!(
            sed_command_is_dangerous("".into(), vec_s(&["-i", "s/a/b/"])),
            Ok(true)
        );
        assert_eq!(
            sed_command_is_dangerous("".into(), vec_s(&["-n", "\u{FEFF}1p"])),
            Ok(false)
        );
        assert_eq!(
            sed_command_is_dangerous("".into(), vec_s(&["-n", "1p\u{2028}"])),
            Ok(true)
        );
    }

    #[test]
    fn jq_and_date_and_ps_and_pyright() {
        assert_eq!(
            jq_command_is_dangerous("".into(), vec_s(&["-r", "--indent", "2", ".foo"])),
            Ok(false)
        );
        assert_eq!(
            jq_command_is_dangerous("".into(), vec_s(&["$ENV_VAR + $ENV"])),
            Ok(true)
        );
        assert_eq!(
            jq_command_is_dangerous("".into(), vec_s(&["$ENV_VAR"])),
            Ok(false)
        );
        assert_eq!(
            jq_command_is_dangerous("".into(), vec_s(&["$env + env"])),
            Ok(true)
        );
        assert_eq!(
            jq_command_is_dangerous("".into(), vec_s(&[".env"])),
            Ok(false)
        );
        assert_eq!(
            jq_command_is_dangerous("".into(), vec_s(&["--", "include \"x\""])),
            Ok(true)
        );
        assert_eq!(
            jq_command_is_dangerous("".into(), vec_s(&["--from-file=a.jq"])),
            Ok(true)
        );

        assert_eq!(
            date_command_is_dangerous("".into(), vec_s(&["-d", "yesterday", "+%Y-%m-%d"])),
            Ok(false)
        );
        assert_eq!(
            date_command_is_dangerous("".into(), vec_s(&["--date=now", "+%s"])),
            Ok(false)
        );
        assert_eq!(
            date_command_is_dangerous("".into(), vec_s(&["01010000"])),
            Ok(true)
        );

        assert_eq!(
            ps_command_is_dangerous("".into(), vec_s(&["aux", "auxE"])),
            Ok(false)
        );
        assert_eq!(
            ps_command_is_dangerous("".into(), vec_s(&["auxe"])),
            Ok(true)
        );
        assert_eq!(
            pyright_command_is_dangerous("".into(), vec_s(&["-w"])),
            Ok(true)
        );
        assert_eq!(
            pyright_command_is_dangerous("".into(), vec_s(&["src"])),
            Ok(false)
        );
    }

    #[test]
    fn man_lsof_tput_ss_test() {
        assert_eq!(
            man_command_is_dangerous("".into(), vec_s(&["-S", "1/2", "ls"])),
            Ok(false)
        );
        assert_eq!(
            man_command_is_dangerous("".into(), vec_s(&["./foo.1"])),
            Ok(true)
        );
        assert_eq!(
            man_command_is_dangerous("".into(), vec_s(&["-k", "a/b"])),
            Ok(false)
        );

        assert_eq!(
            lsof_command_is_dangerous("".into(), vec_s(&["-i", ":8080"])),
            Ok(false)
        );
        assert_eq!(
            lsof_command_is_dangerous("".into(), vec_s(&["-aiTCP@example.com:80"])),
            Ok(true)
        );
        assert_eq!(
            lsof_command_is_dangerous("".into(), vec_s(&["-i", "@127.0.0.1:80"])),
            Ok(false)
        );
        assert_eq!(
            lsof_command_is_dangerous("".into(), vec_s(&["-i\u{FEFF}@host"])),
            Ok(false)
        );
        assert_eq!(
            lsof_command_is_dangerous("".into(), vec_s(&["-i\u{0085}@host"])),
            Ok(true)
        );

        assert_eq!(
            tput_command_is_dangerous("".into(), vec_s(&["-T", "reset", "cols"])),
            Ok(false)
        );
        assert_eq!(
            tput_command_is_dangerous("".into(), vec_s(&["reset"])),
            Ok(true)
        );
        assert_eq!(
            tput_command_is_dangerous("".into(), vec_s(&["-xS"])),
            Ok(true)
        );

        assert_eq!(
            ss_command_is_dangerous("".into(), vec_s(&["-tln", "sport", "=", ":80"])),
            Ok(false)
        );
        assert_eq!(
            ss_command_is_dangerous("".into(), vec_s(&["dst", "example.com"])),
            Ok(true)
        );
        assert_eq!(
            ss_command_is_dangerous("".into(), vec_s(&["dst", "fe80::1"])),
            Ok(false)
        );
        assert_eq!(
            ss_command_is_dangerous("".into(), vec_s(&["dst", "ab.cd"])),
            Ok(true)
        );

        assert_eq!(
            test_command_is_dangerous("".into(), vec_s(&["-0x1aF", "-eq", "16#ff"])),
            Ok(false)
        );
        assert_eq!(
            test_command_is_dangerous("".into(), vec_s(&["a[0]", "-eq", "1"])),
            Ok(true)
        );
        assert_eq!(
            test_command_is_dangerous("".into(), vec_s(&["-t", "foo"])),
            Ok(true)
        );
    }

    #[test]
    fn xargs_gh_docker_zip_win_xxd_uniq_tar() {
        assert_eq!(
            xargs_command_is_dangerous("".into(), vec_s(&["-n", "1", "echo"])),
            Ok(false)
        );
        assert_eq!(
            xargs_command_is_dangerous("".into(), vec_s(&["--", ""])),
            Ok(true)
        );
        assert_eq!(
            xargs_command_is_dangerous("".into(), vec_s(&["rm"])),
            Ok(true)
        );

        assert_eq!(
            gh_command_is_dangerous("".into(), vec_s(&["pr", "view", "owner/repo"])),
            Ok(false)
        );
        assert_eq!(
            gh_command_is_dangerous("".into(), vec_s(&["--repo=https://evil/a/b"])),
            Ok(true)
        );

        assert_eq!(
            docker_command_is_dangerous("".into(), vec_s(&["ps"])),
            Ok(false)
        );
        assert_eq!(
            has_dangerous_docker_option(vec_s(&["-vH", "tcp://x"])),
            Ok(true)
        );
        assert_eq!(
            has_dangerous_docker_option(vec_s(&["-v1H", "--hostname=foo"])),
            Ok(false)
        );

        assert_eq!(
            zipinfo_command_is_dangerous("".into(), vec_s(&["-1", "-O\nfoo", "a.zip"])),
            Ok(false)
        );
        assert_eq!(
            zipinfo_command_is_dangerous("".into(), vec_s(&["-:-l", "a.zip"])),
            Ok(true)
        );
        assert_eq!(
            unzip_command_is_dangerous("".into(), vec_s(&["-l", "a.zip"])),
            Ok(false)
        );
        assert_eq!(
            unzip_command_is_dangerous("".into(), vec_s(&["-O", "-l", "a.zip"])),
            Ok(true)
        );
        assert_eq!(
            unzip_command_is_dangerous("".into(), vec_s(&["a.zip"])),
            Ok(true)
        );

        assert_eq!(
            findstr_command_is_dangerous("".into(), vec_s(&["/F:\\\\srv\\share"])),
            Ok(true)
        );
        assert_eq!(
            findstr_command_is_dangerous("".into(), vec_s(&["/A:\\\\srv\\share"])),
            Ok(false)
        );
        assert_eq!(
            where_command_is_dangerous("".into(), vec_s(&["/R", "/ignored", "git"])),
            Ok(false)
        );
        assert_eq!(
            where_command_is_dangerous("".into(), vec_s(&["/X", "git"])),
            Ok(true)
        );

        assert_eq!(
            xxd_command_is_dangerous("".into(), vec_s(&["-l", "16", "in.bin"])),
            Ok(false)
        );
        assert_eq!(
            xxd_command_is_dangerous("".into(), vec_s(&["in.bin", "out.bin"])),
            Ok(true)
        );
        assert_eq!(
            xxd_command_is_dangerous("".into(), vec_s(&["-:"])),
            Ok(true)
        );

        assert_eq!(
            uniq_command_is_dangerous("".into(), vec_s(&["-f", "2", "in.txt"])),
            Ok(false)
        );
        assert_eq!(
            uniq_command_is_dangerous("".into(), vec_s(&["-f", "abc", "in.txt"])),
            Ok(true)
        );
        assert_eq!(
            uniq_command_is_dangerous("".into(), vec_s(&["in.txt", "out.txt"])),
            Ok(true)
        );

        assert_eq!(
            tar_command_is_dangerous("".into(), vec_s(&["--version"])),
            Ok(false)
        );
        assert_eq!(
            tar_command_is_dangerous("".into(), vec_s(&["tzf", "a.tgz"])),
            Ok(false)
        );
        assert_eq!(
            tar_command_is_dangerous(
                "".into(),
                vec_s(&["--list", "--file=a.tar", "--exclude=*.o"])
            ),
            Ok(false)
        );
        assert_eq!(
            tar_command_is_dangerous("".into(), vec_s(&["-tf", "a.tar", "--", "--to-command=sh"])),
            Ok(false)
        );
        assert_eq!(
            tar_command_is_dangerous("".into(), vec_s(&["tf", "D:\\a.tar"])),
            Ok(true)
        );
        assert_eq!(
            tar_command_is_dangerous("".into(), vec_s(&["tf", "D:\\a.tar", "--force-local"])),
            Ok(false)
        );
        assert_eq!(
            tar_command_is_dangerous("".into(), vec_s(&["tf", "\\\\srv\\a.tar"])),
            Ok(true)
        );
    }
}
