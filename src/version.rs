use std::cmp::Ordering;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Ge,
    Le,
    Eq,
    Lt,
    Gt,
    Ne,
    Compatible,
    Caret,
}

impl fmt::Display for Op {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Op::Ge => ">=",
            Op::Le => "<=",
            Op::Eq => "==",
            Op::Lt => "<",
            Op::Gt => ">",
            Op::Ne => "!=",
            Op::Compatible => "~=",
            Op::Caret => "^",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constraint {
    pub name: String,
    pub op: Option<Op>,
    pub version: Option<Vec<u64>>,
    pub raw: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub input: String,
    pub reason: String,
}

impl Constraint {
    pub fn parse(raw: &str) -> Result<Constraint, ParseError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(ParseError {
                input: raw.to_string(),
                reason: "empty requires entry".to_string(),
            });
        }
        let ops: [&str; 8] = [">=", "<=", "==", "!=", "~=", "^", "<", ">"];
        for op in ops {
            if let Some(idx) = trimmed.find(op) {
                let name = trimmed[..idx].trim();
                let ver_str = trimmed[idx + op.len()..].trim();
                let op_enum = match op {
                    ">=" => Op::Ge,
                    "<=" => Op::Le,
                    "==" => Op::Eq,
                    "!=" => Op::Ne,
                    "~=" => Op::Compatible,
                    "^" => Op::Caret,
                    "<" => Op::Lt,
                    ">" => Op::Gt,
                    _ => unreachable!(),
                };
                if name.is_empty() {
                    return Err(ParseError {
                        input: raw.to_string(),
                        reason: format!("missing name before {op}"),
                    });
                }
                if name.contains(|c: char| matches!(c, '>' | '<' | '=' | '~' | '^')) {
                    return Err(ParseError {
                        input: raw.to_string(),
                        reason: format!("name \"{name}\" contains an operator character — multi-op ranges like \"a>=1,<2\" are not supported in v1"),
                    });
                }
                if ver_str.contains(|c: char| matches!(c, '>' | '<' | '=' | '~' | '^' | ',')) {
                    return Err(ParseError {
                        input: raw.to_string(),
                        reason: format!("version \"{ver_str}\" has a second operator or comma — multi-op ranges like \"a>=1,<2\" are not supported in v1"),
                    });
                }
                if ver_str.contains(|c: char| matches!(c, '-' | '+')) {
                    return Err(ParseError {
                        input: raw.to_string(),
                        reason: format!("version \"{ver_str}\" has a pre-release or build tag (-alpha, +build) — not supported in v1, use plain digits and dots"),
                    });
                }
                let version = parse_version(ver_str).ok_or_else(|| ParseError {
                    input: raw.to_string(),
                    reason: format!(
                        "cannot parse version \"{ver_str}\" — use digits and dots, like 1.2 or 3.11.4"
                    ),
                })?;
                return Ok(Constraint {
                    name: name.to_string(),
                    op: Some(op_enum),
                    version: Some(version),
                    raw: raw.to_string(),
                });
            }
        }
        Ok(Constraint {
            name: trimmed.to_string(),
            op: None,
            version: None,
            raw: raw.to_string(),
        })
    }

    pub fn satisfies(&self, installed: &Version) -> bool {
        let Some(op) = &self.op else {
            return true;
        };
        let Some(need) = &self.version else {
            return true;
        };
        match op {
            Op::Ge => installed.cmp_parts(need) != Ordering::Less,
            Op::Le => installed.cmp_parts(need) != Ordering::Greater,
            Op::Eq => installed.cmp_parts(need) == Ordering::Equal,
            Op::Ne => installed.cmp_parts(need) != Ordering::Equal,
            Op::Lt => installed.cmp_parts(need) == Ordering::Less,
            Op::Gt => installed.cmp_parts(need) == Ordering::Greater,
            Op::Compatible => compatible_satisfies(need, installed),
            Op::Caret => {
                if installed.cmp_parts(need) == Ordering::Less {
                    return false;
                }
                installed.major() == need[0]
            }
        }
    }

    pub fn intersects(&self, other: &Constraint) -> bool {
        if self.name != other.name {
            return false;
        }
        if self.op.is_none() || other.op.is_none() {
            return true;
        }
        let a = bound(self.op.unwrap(), self.version.as_deref().unwrap_or(&[]));
        let b = bound(other.op.unwrap(), other.version.as_deref().unwrap_or(&[]));
        if !bounds_overlap(&a, &b) {
            return false;
        }
        if !a.excluded.is_empty() || !b.excluded.is_empty() {
            let merged_lo = merge_lower(a.lo.as_ref(), b.lo.as_ref());
            let merged_hi = merge_upper(a.hi.as_ref(), b.hi.as_ref());
            for ex in a.excluded.iter().chain(b.excluded.iter()) {
                if in_range(ex, merged_lo.as_ref(), merged_hi.as_ref()) {
                    return false;
                }
            }
        }
        true
    }
}

fn compatible_satisfies(need: &[u64], installed: &Version) -> bool {
    if installed.cmp_parts(need) == Ordering::Less {
        return false;
    }
    if need.len() < 2 {
        return installed.major() == need[0];
    }
    let upper = compatible_upper(need);
    installed.cmp_parts(&upper) == Ordering::Less
}

fn compatible_upper(need: &[u64]) -> Vec<u64> {
    let mut hi = need.to_vec();
    if hi.len() >= 2 {
        let idx = hi.len() - 2;
        hi[idx] += 1;
        let last = hi.len() - 1;
        hi[last] = 0;
    } else if hi.len() == 1 {
        hi[0] += 1;
    }
    hi
}

fn in_range(ver: &[u64], lo: Option<&(Vec<u64>, bool)>, hi: Option<&(Vec<u64>, bool)>) -> bool {
    if let Some((lv, li)) = lo {
        match cmp_versions(ver, lv) {
            Ordering::Less => return false,
            Ordering::Equal if !li => return false,
            _ => {}
        }
    }
    if let Some((hv, hi)) = hi {
        match cmp_versions(ver, hv) {
            Ordering::Greater => return false,
            Ordering::Equal if !hi => return false,
            _ => {}
        }
    }
    true
}

fn cmp_versions(a: &[u64], b: &[u64]) -> Ordering {
    let len = a.len().max(b.len());
    for i in 0..len {
        let av = a.get(i).copied().unwrap_or(0);
        let bv = b.get(i).copied().unwrap_or(0);
        match av.cmp(&bv) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    Ordering::Equal
}

#[derive(Debug, Clone)]
pub struct Version {
    pub parts: Vec<u64>,
}

impl Version {
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim().trim_start_matches('v');
        let parts: Vec<u64> = s
            .split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse().ok())
            .collect();
        if parts.is_empty() {
            return None;
        }
        Some(Version {
            parts,
        })
    }

    pub fn major(&self) -> u64 {
        self.parts.first().copied().unwrap_or(0)
    }

    pub fn cmp_parts(&self, other: &[u64]) -> Ordering {
        let len = self.parts.len().max(other.len());
        for i in 0..len {
            let a = self.parts.get(i).copied().unwrap_or(0);
            let b = other.get(i).copied().unwrap_or(0);
            match a.cmp(&b) {
                Ordering::Equal => continue,
                other => return other,
            }
        }
        Ordering::Equal
    }
}

fn parse_version(s: &str) -> Option<Vec<u64>> {
    Version::parse(s).map(|v| v.parts)
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
struct Bound {
    lo: Option<(Vec<u64>, bool)>,
    hi: Option<(Vec<u64>, bool)>,
    exact: Option<Vec<u64>>,
    excluded: Vec<Vec<u64>>,
}

fn bound(op: Op, ver: &[u64]) -> Bound {
    match op {
        Op::Ge => Bound {
            lo: Some((ver.to_vec(), true)),
            hi: None,
            exact: None,
            excluded: vec![],
        },
        Op::Gt => Bound {
            lo: Some((ver.to_vec(), false)),
            hi: None,
            exact: None,
            excluded: vec![],
        },
        Op::Le => Bound {
            lo: None,
            hi: Some((ver.to_vec(), true)),
            exact: None,
            excluded: vec![],
        },
        Op::Lt => Bound {
            lo: None,
            hi: Some((ver.to_vec(), false)),
            exact: None,
            excluded: vec![],
        },
        Op::Eq => Bound {
            lo: None,
            hi: None,
            exact: Some(ver.to_vec()),
            excluded: vec![],
        },
        Op::Ne => Bound {
            lo: None,
            hi: None,
            exact: None,
            excluded: vec![ver.to_vec()],
        },
        Op::Compatible => {
            if ver.is_empty() {
                return Bound {
                    lo: None,
                    hi: None,
                    exact: None,
                    excluded: vec![],
                };
            }
            let mut hi = ver.to_vec();
            if hi.len() >= 2 {
                hi[1] += 1;
                for i in 2..hi.len() {
                    hi[i] = 0;
                }
            } else if hi.len() == 1 {
                hi[0] += 1;
            }
            Bound {
                lo: Some((ver.to_vec(), true)),
                hi: Some((hi, false)),
                exact: None,
                excluded: vec![],
            }
        }
        Op::Caret => {
            if ver.is_empty() {
                return Bound {
                    lo: None,
                    hi: None,
                    exact: None,
                    excluded: vec![],
                };
            }
            let mut hi = ver.to_vec();
            hi[0] += 1;
            for i in 1..hi.len() {
                hi[i] = 0;
            }
            Bound {
                lo: Some((ver.to_vec(), true)),
                hi: Some((hi, false)),
                exact: None,
                excluded: vec![],
            }
        }
    }
}

fn bounds_overlap(a: &Bound, b: &Bound) -> bool {
    let (a_lo, a_hi) = effective_range(a);
    let (b_lo, b_hi) = effective_range(b);
    let merged_lo = merge_lower(a_lo.as_ref(), b_lo.as_ref());
    let merged_hi = merge_upper(a_hi.as_ref(), b_hi.as_ref());
    match (merged_lo, merged_hi) {
        (Some((lv, li)), Some((hv, hi))) => match lv.cmp_slice(&hv) {
            Ordering::Less => true,
            Ordering::Greater => false,
            Ordering::Equal => li && hi,
        },
        _ => true,
    }
}

fn effective_range(b: &Bound) -> (Option<(Vec<u64>, bool)>, Option<(Vec<u64>, bool)>) {
    if let Some(exact) = &b.exact {
        (Some((exact.clone(), true)), Some((exact.clone(), true)))
    } else {
        (b.lo.clone(), b.hi.clone())
    }
}

fn merge_lower(
    a: Option<&(Vec<u64>, bool)>,
    b: Option<&(Vec<u64>, bool)>,
) -> Option<(Vec<u64>, bool)> {
    match (a, b) {
        (None, None) => None,
        (Some((v, i)), None) | (None, Some((v, i))) => Some((v.clone(), *i)),
        (Some((av, ai)), Some((bv, bi))) => match av.cmp_slice(bv) {
            Ordering::Greater => Some((av.clone(), *ai)),
            Ordering::Less => Some((bv.clone(), *bi)),
            Ordering::Equal => Some((av.clone(), *ai && *bi)),
        },
    }
}

fn merge_upper(
    a: Option<&(Vec<u64>, bool)>,
    b: Option<&(Vec<u64>, bool)>,
) -> Option<(Vec<u64>, bool)> {
    match (a, b) {
        (None, None) => None,
        (Some((v, i)), None) | (None, Some((v, i))) => Some((v.clone(), *i)),
        (Some((av, ai)), Some((bv, bi))) => match av.cmp_slice(bv) {
            Ordering::Less => Some((av.clone(), *ai)),
            Ordering::Greater => Some((bv.clone(), *bi)),
            Ordering::Equal => Some((av.clone(), *ai && *bi)),
        },
    }
}

trait CmpSlice {
    fn cmp_slice(&self, other: &[u64]) -> Ordering;
}

impl CmpSlice for Vec<u64> {
    fn cmp_slice(&self, other: &[u64]) -> Ordering {
        let len = self.len().max(other.len());
        for i in 0..len {
            let a = self.get(i).copied().unwrap_or(0);
            let b = other.get(i).copied().unwrap_or(0);
            match a.cmp(&b) {
                Ordering::Equal => continue,
                other => return other,
            }
        }
        Ordering::Equal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cons(s: &str) -> Constraint {
        Constraint::parse(s).unwrap()
    }

    fn ver(s: &str) -> Version {
        Version {
            parts: parse_version(s).unwrap(),
        }
    }

    #[test]
    fn parses_bare_name() {
        let c = cons("ffmpeg");
        assert_eq!(c.name, "ffmpeg");
        assert!(c.op.is_none());
    }

    #[test]
    fn parses_ge() {
        let c = cons("python>=3.11");
        assert_eq!(c.name, "python");
        assert_eq!(c.op, Some(Op::Ge));
        assert_eq!(c.version, Some(vec![3, 11]));
    }

    #[test]
    fn parses_caret() {
        let c = cons("browser_cookie3^0.16");
        assert_eq!(c.name, "browser_cookie3");
        assert_eq!(c.op, Some(Op::Caret));
    }

    #[test]
    fn rejects_empty() {
        assert!(Constraint::parse("").is_err());
    }

    #[test]
    fn rejects_missing_name() {
        let e = Constraint::parse(">=3.11").unwrap_err();
        assert!(e.reason.contains("missing name"));
    }

    #[test]
    fn rejects_bad_version() {
        let e = Constraint::parse("python>=abc").unwrap_err();
        assert!(e.reason.contains("cannot parse version"));
    }

    #[test]
    fn satisfies_ge_higher_minor() {
        let c = cons("python>=3.11");
        assert!(c.satisfies(&ver("3.12.0")));
    }

    #[test]
    fn rejects_ge_lower_minor() {
        let c = cons("python>=3.11");
        assert!(!c.satisfies(&ver("3.10.0")));
    }

    #[test]
    fn eq_strict() {
        let c = cons("ffmpeg==4.4");
        assert!(c.satisfies(&ver("4.4")));
        assert!(!c.satisfies(&ver("4.4.1")));
    }

    #[test]
    fn bare_name_satisfies_anything() {
        let c = cons("ffmpeg");
        assert!(c.satisfies(&ver("0.0.1")));
    }

    #[test]
    fn caret_within_same_major() {
        let c = cons("dep^1.2");
        assert!(c.satisfies(&ver("1.2.5")));
        assert!(c.satisfies(&ver("1.9.9")));
        assert!(!c.satisfies(&ver("2.0.0")));
        assert!(!c.satisfies(&ver("1.1.9")));
    }

    #[test]
    fn version_parse_strips_v_prefix() {
        let v = Version::parse("v3.11.2").unwrap();
        assert_eq!(v.parts, vec![3, 11, 2]);
    }

    #[test]
    fn version_parse_handles_short() {
        let v = Version::parse("3").unwrap();
        assert_eq!(v.parts, vec![3]);
    }

    #[test]
    fn intersects_identical_ge() {
        let a = cons("python>=3.11");
        let b = cons("python>=3.11");
        assert!(a.intersects(&b));
    }

    #[test]
    fn intersects_ge_lower_with_ge_higher() {
        let a = cons("python>=3.10");
        let b = cons("python>=3.13");
        assert!(a.intersects(&b));
    }

    #[test]
    fn no_intersect_ge_with_lt_below() {
        let a = cons("python>=3.11");
        let b = cons("python<3.10");
        assert!(!a.intersects(&b));
    }

    #[test]
    fn no_intersect_eq_with_eq_different() {
        let a = cons("python==3.11");
        let b = cons("python==3.12");
        assert!(!a.intersects(&b));
    }

    #[test]
    fn intersect_eq_inside_ge() {
        let a = cons("python>=3.11");
        let b = cons("python==3.12");
        assert!(a.intersects(&b));
    }

    #[test]
    fn no_intersect_eq_outside_ge() {
        let a = cons("python>=3.13");
        let b = cons("python==3.11");
        assert!(!a.intersects(&b));
    }

    #[test]
    fn bare_intersects_anything_same_name() {
        let a = cons("ffmpeg");
        let b = cons("ffmpeg>=4.4");
        assert!(a.intersects(&b));
    }

    #[test]
    fn different_names_never_intersect() {
        let a = cons("python>=3.11");
        let b = cons("node>=18");
        assert!(!a.intersects(&b));
    }

    #[test]
    fn caret_intersects_caret_same_major() {
        let a = cons("dep^1.2");
        let b = cons("dep^1.5");
        assert!(a.intersects(&b));
    }

    #[test]
    fn caret_no_intersect_different_major() {
        let a = cons("dep^1.2");
        let b = cons("dep^2.0");
        assert!(!a.intersects(&b));
    }

    #[test]
    fn compatible_satisfies_three_segment() {
        let c = cons("dep~=3.11.4");
        assert!(c.satisfies(&ver("3.11.5")));
        assert!(c.satisfies(&ver("3.11.99")));
        assert!(!c.satisfies(&ver("3.12.0")), "~=3.11.4 should reject 3.12.0");
        assert!(!c.satisfies(&ver("3.11.3")), "~=3.11.4 should reject 3.11.3");
    }

    #[test]
    fn compatible_satisfies_two_segment() {
        let c = cons("dep~=3.11");
        assert!(c.satisfies(&ver("3.11.0")));
        assert!(c.satisfies(&ver("3.11.99")));
        assert!(c.satisfies(&ver("3.12.0")));
        assert!(!c.satisfies(&ver("3.10.0")));
        assert!(!c.satisfies(&ver("4.0.0")));
    }

    #[test]
    fn ne_intersects_eq_same_version_returns_false() {
        let a = cons("python!=3.11");
        let b = cons("python==3.11");
        assert!(!a.intersects(&b), "!=3.11 and ==3.11 are mutually exclusive");
    }

    #[test]
    fn ne_intersects_ge_different_version_returns_true() {
        let a = cons("python!=3.11");
        let b = cons("python>=3.12");
        assert!(a.intersects(&b));
    }

    #[test]
    fn ne_satisfies_correctly() {
        let c = cons("python!=3.11");
        assert!(!c.satisfies(&ver("3.11.0")));
        assert!(c.satisfies(&ver("3.12.0")));
    }

    #[test]
    fn rejects_multi_op_range() {
        let e = Constraint::parse("python>=3.9,<3.13").unwrap_err();
        assert!(e.reason.contains("second operator") || e.reason.contains("comma"));
    }

    #[test]
    fn rejects_prerelease_tag() {
        let e = Constraint::parse("python>=1.0-alpha").unwrap_err();
        assert!(e.reason.contains("pre-release") || e.reason.contains("-"));
    }

    #[test]
    fn rejects_build_metadata() {
        let e = Constraint::parse("python==1.0+build").unwrap_err();
        assert!(e.reason.contains("build") || e.reason.contains("+"));
    }
}
