//! OpenSSH pattern matching: `*` and `?` wildcards, `!` negation (`match.c`).

/// Whether `name` matches `pattern` (`*` any run, `?` one character). Case-insensitive, as
/// OpenSSH lower-cases host names before matching.
#[must_use]
pub fn wildcard_match(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    glob_chars(&p, &n)
}

/// Case-sensitive wildcard match, for file names.
#[must_use]
pub fn wildcard_match_exact(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    glob_chars(&p, &n)
}

fn glob_chars(p: &[char], n: &[char]) -> bool {
    // Iterative matcher with single-star backtracking.
    let (mut pi, mut ni) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ni));
            pi += 1;
        } else if let Some((sp, sn)) = star {
            pi = sp + 1;
            ni = sn + 1;
            star = Some((sp, sn + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// Whether a pattern contains wildcards or negation, so it never names one concrete host.
#[must_use]
pub fn is_wildcard(pattern: &str) -> bool {
    pattern.starts_with('!') || pattern.contains(['*', '?'])
}

/// OpenSSH `Host` semantics: matches if some positive pattern matches and no negated
/// pattern does.
#[must_use]
pub fn host_patterns_match<S: AsRef<str>>(patterns: &[S], name: &str) -> bool {
    let mut matched = false;
    for p in patterns {
        let p = p.as_ref();
        if let Some(neg) = p.strip_prefix('!') {
            if wildcard_match(neg, name) {
                return false;
            }
        } else if wildcard_match(p, name) {
            matched = true;
        }
    }
    matched
}

/// A comma-separated pattern list (as in `Match host a,b,!c`).
#[must_use]
pub fn pattern_list_match(list: &str, name: &str) -> bool {
    let patterns: Vec<&str> = list
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    host_patterns_match(&patterns, name)
}
