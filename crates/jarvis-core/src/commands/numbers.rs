// Russian number words: "тридцать пять" -> 35, "первая" -> 1

const WORDS: &[(&str, u32)] = &[
    ("ноль", 0), ("один", 1), ("одну", 1), ("одна", 1), ("одного", 1), ("два", 2), ("две", 2), ("три", 3),
    ("четыре", 4), ("пять", 5), ("шесть", 6), ("семь", 7), ("восемь", 8), ("девять", 9),
    ("десять", 10), ("одиннадцать", 11), ("двенадцать", 12), ("тринадцать", 13),
    ("четырнадцать", 14), ("пятнадцать", 15), ("шестнадцать", 16), ("семнадцать", 17),
    ("восемнадцать", 18), ("девятнадцать", 19), ("двадцать", 20), ("тридцать", 30),
    ("сорок", 40), ("пятьдесят", 50), ("шестьдесят", 60), ("семьдесят", 70),
    ("восемьдесят", 80), ("девяносто", 90), ("сто", 100), ("двести", 200), ("триста", 300),
    ("четыреста", 400), ("пятьсот", 500), ("шестьсот", 600), ("семьсот", 700),
    ("восемьсот", 800), ("девятьсот", 900),
];

// stems, the ending depends on the gender and the case
const ORDINALS: &[(&str, u32)] = &[
    ("перв", 1), ("втор", 2), ("трет", 3), ("четверт", 4), ("пят", 5), ("шест", 6),
    ("седьм", 7), ("восьм", 8), ("девят", 9), ("десят", 10),
];
const ORDINAL_ENDINGS: &[&str] = &["ый", "ий", "ой", "ая", "ую", "ое", "ья", "ью", "ье", "ые", "ьем", "ом"];

fn word_value(word: &str) -> Option<u32> {
    if let Some((_, value)) = WORDS.iter().find(|(w, _)| *w == word) {
        return Some(*value);
    }
    ORDINALS.iter()
        .find(|(stem, _)| word.strip_prefix(stem).is_some_and(|end| ORDINAL_ENDINGS.contains(&end)))
        .map(|(_, value)| *value)
}

// expects normalized text (lower case, "е" instead of "ё")
pub fn parse(text: &str) -> Option<u32> {
    let text = text.trim();
    if let Ok(value) = text.parse() {
        return Some(value);
    }

    let mut total = 0;
    let mut last_rank = u32::MAX;
    for word in text.split_whitespace() {
        let value = word_value(word)?;
        // "двадцать пять" is a number, "пять двадцать" is not
        let rank = match value {
            100.. => 100,
            20.. => 10,
            _ => 1,
        };
        if rank >= last_rank || (value == 0 && last_rank != u32::MAX) {
            return None;
        }
        // "двадцать пятнадцать"
        if last_rank == 10 && value >= 10 {
            return None;
        }
        last_rank = rank;
        total += value;
    }

    (last_rank != u32::MAX).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn numbers() {
        assert_eq!(parse("тридцать пять"), Some(35));
        assert_eq!(parse("сто двадцать"), Some(120));
        assert_eq!(parse("сто пятнадцать"), Some(115));
        assert_eq!(parse("45"), Some(45));
        assert_eq!(parse("первую"), Some(1));
        assert_eq!(parse("четвертая"), Some(4));
        assert_eq!(parse("третью"), Some(3));
        assert_eq!(parse("ноль"), Some(0));
        for bad in ["", "много", "пять двадцать", "двадцать пятнадцать", "двадцать ноль"] {
            assert_eq!(parse(bad), None, "{}", bad);
        }
    }
}
