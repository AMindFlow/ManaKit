#[path = "vault_unicode_data.rs"]
mod data;

fn ccc(c: char) -> u8 {
    data::CCC
        .binary_search_by_key(&c, |&(key, _)| key)
        .map_or(0, |i| data::CCC[i].1)
}

fn compose(a: char, b: char) -> Option<char> {
    let (a, b) = (a as u32, b as u32);
    if (0x1100..0x1113).contains(&a) && (0x1161..0x1176).contains(&b) {
        return char::from_u32(0xac00 + (a - 0x1100) * 588 + (b - 0x1161) * 28);
    }
    if (0xac00..0xd7a4).contains(&a)
        && (a - 0xac00).is_multiple_of(28)
        && (0x11a8..0x11c3).contains(&b)
    {
        return char::from_u32(a + b - 0x11a7);
    }
    let pair = (char::from_u32(a)?, char::from_u32(b)?);
    data::COMPOSE
        .binary_search_by_key(&pair, |&(key, _)| key)
        .ok()
        .map(|i| data::COMPOSE[i].1)
}

pub(super) fn nfc(text: &str) -> String {
    let mut decomposed = Vec::new();
    for c in text.chars() {
        let n = c as u32;
        if (0xac00..0xd7a4).contains(&n) {
            let s = n - 0xac00;
            decomposed.push(char::from_u32(0x1100 + s / 588).unwrap());
            decomposed.push(char::from_u32(0x1161 + s % 588 / 28).unwrap());
            if !s.is_multiple_of(28) {
                decomposed.push(char::from_u32(0x11a7 + s % 28).unwrap());
            }
        } else if let Ok(i) = data::DECOMP.binary_search_by_key(&c, |&(key, _)| key) {
            decomposed.extend(data::DECOMP[i].1.chars());
        } else {
            decomposed.push(c);
        }
    }
    // Stable canonical ordering within each combining sequence.
    for i in 1..decomposed.len() {
        let class = ccc(decomposed[i]);
        let mut j = i;
        while class != 0 && j > 0 && ccc(decomposed[j - 1]) > class {
            decomposed.swap(j, j - 1);
            j -= 1;
        }
    }
    let mut out = Vec::new();
    let mut starter = None;
    let mut last_class = 0;
    for c in decomposed {
        let class = ccc(c);
        if let Some(i) = starter {
            if last_class == 0 || last_class < class {
                if let Some(composed) = compose(out[i], c) {
                    out[i] = composed;
                    continue;
                }
            }
        }
        if class == 0 {
            starter = Some(out.len());
        }
        last_class = class;
        out.push(c);
    }
    out.into_iter().collect()
}
