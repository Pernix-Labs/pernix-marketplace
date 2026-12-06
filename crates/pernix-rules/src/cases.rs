//! Test-cases doc case id grammar (R7.1, Q2). Pure.
//!
//! A case is a `### TC<n> <title>` heading (`n` 1-999, no leading zero) followed, before the
//! next `##`/`###` heading or EOF, by a `Covers: R1.1-R1.3, R2.4` line. Ids are unique and
//! there is at least one case. Other lines are free. Fenced code blocks are skipped.

/// Case ids in file order, or the 1-based line of the first grammar error.
pub fn parse_case_ids(md: &str) -> Result<Vec<&str>, u32> {
    let mut ids: Vec<&str> = Vec::new();
    // Heading line of the case still waiting for its `Covers:` line.
    let mut open: Option<u32> = None;
    let mut fence = false;
    let mut last = 0;
    for (i, line) in md.lines().enumerate() {
        let n = u32::try_from(i).map_or(u32::MAX, |i| i.saturating_add(1));
        last = n;
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        if line.starts_with("## ") || line.starts_with("### ") {
            if let Some(h) = open {
                return Err(h);
            }
            if let Some(rest) = line.strip_prefix("### TC") {
                let id = case_heading(line, rest).ok_or(n)?;
                if ids.contains(&id) {
                    return Err(n);
                }
                ids.push(id);
                open = Some(n);
            }
        } else if let Some(list) = t.strip_prefix("Covers:")
            && open.is_some()
        {
            if !covers(list) {
                return Err(n);
            }
            open = None;
        }
    }
    match (open, ids.is_empty()) {
        (Some(h), _) => Err(h),
        (None, true) => Err(last.max(1)),
        (None, false) => Ok(ids),
    }
}

/// `TC<n>` of a `### TC<n> <title>` heading; `rest` follows `### TC`.
fn case_heading<'a>(line: &'a str, rest: &str) -> Option<&'a str> {
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let title = rest.get(digits..)?.strip_prefix(' ')?;
    let ok = (1..=3).contains(&digits)
        && !rest.starts_with('0')
        && title.chars().next().is_some_and(|c| !c.is_whitespace());
    ok.then(|| line.get(4..6 + digits)).flatten()
}

/// `R<n>.<n>` items or `R<n>.<n>-R<n>.<n>` ranges, `,` separated, at least one.
fn covers(list: &str) -> bool {
    let req = |s: &str| {
        s.strip_prefix('R')
            .and_then(|s| s.split_once('.'))
            .is_some_and(|(a, b)| num(a) && num(b))
    };
    list.split(',').all(|item| {
        let item = item.trim();
        match item.split_once('-') {
            Some((a, b)) => req(a.trim()) && req(b.trim()),
            None => req(item),
        }
    })
}

fn num(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}
