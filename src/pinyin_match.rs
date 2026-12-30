//! Fast lazy Chinese Pinyin (full + initials) and wildcard matching.
//! Pinyin is only computed at search time when an ASCII token fails substring matching on a CJK name.

use pinyin::ToPinyin;

fn pinyin_matches(token: &str, name: &str) -> bool {
    if name.is_ascii() || !token.is_ascii() {
        return false;
    }
    let mut full = String::with_capacity(name.len() * 2);
    let mut init = String::with_capacity(name.len());

    for ch in name.chars() {
        if let Some(py) = ch.to_pinyin() {
            let plain = py.plain();
            full.push_str(plain);
            if let Some(first) = plain.chars().next() {
                init.push(first);
            }
        } else {
            for lc in ch.to_lowercase() {
                full.push(lc);
                init.push(lc);
            }
        }
    }

    if token.contains('*') || token.contains('?') {
        wildcard_match(token, &full) || wildcard_match(token, &init)
    } else {
        init.contains(token) || full.contains(token)
    }
}

/// Checks if `token` (already lowercased) matches a file's name/path or lazy pinyin.
pub fn token_matches(token: &str, name: &str, name_lower: &str, dir_lower: &str) -> bool {
    if token.contains('*') || token.contains('?') {
        return wildcard_match(token, name_lower)
            || wildcard_match(token, dir_lower)
            || pinyin_matches(token, name);
    }

    if token.contains('\\') || token.contains('/') || token.contains(':') {
        return dir_lower.contains(token) || name_lower.contains(token);
    }

    if name_lower.contains(token) {
        return true;
    }

    pinyin_matches(token, name)
}

/// Simple iterative glob matcher supporting `*` and `?` (case already lowered).
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx: usize = 0;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}
