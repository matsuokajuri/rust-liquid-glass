//! Finding text by what was typed, as the original leaves it to UI SDK (its `fold`, `matches` and type-ahead): letters
//! count as the same whatever their case and their accents, and letters typed one after the other look for what begins
//! with them.

/// The letters a browser takes for a plain one when it searches (`Intl.Collator`, sensitivity `base`): Latin, Greek
/// and Cyrillic.
#[rustfmt::skip]
const ACCENTED: &[(char, &str)] = &[
    ('a', "àáâãäåāăąǎǟǡǻȁȃȧᴬᵃḁạảấầẩẫậắằẳẵặ"),
    ('b', "ᴮᵇḃḅḇ"),
    ('c', "çćĉċčᶜḉ"),
    ('d', "ðďđᴰᵈᶞḋḍḏḑḓ"),
    ('e', "èéêëēĕėęěȅȇȩᴱᵉḕḗḙḛḝẹẻẽếềểễệ"),
    ('f', "ᶠḟ"),
    ('g', "ĝğġģǧǵᴳᵍᵹḡ"),
    ('h', "ĥħȟʰᴴḣḥḧḩḫẖ"),
    ('i', "ìíîïĩīĭįǐȉȋᴵᵢḭḯỉị"),
    ('j', "ĵǰʲᴶ"),
    ('k', "ķǩᴷᵏḱḳḵ"),
    ('l', "ĺļľŀłˡᴸḷḹḻḽ"),
    ('m', "ᴹᵐḿṁṃ"),
    ('n', "ñńņňǹᴺṅṇṉṋ"),
    ('o', "òóôõöøōŏőơǒǫǭȍȏȫȭȯȱᴼᵒṍṏṑṓọỏốồổỗộớờởỡợ"),
    ('p', "ᴾᵖṕṗ"),
    ('r', "ŕŗřȑȓʳᴿᵣṙṛṝṟ"),
    ('s', "śŝşšſșˢṡṣṥṧṩ"),
    ('t', "ţťțᵀᵗṫṭṯṱẗ"),
    ('u', "ùúûüũūŭůűųưǔǖǘǚǜȕȗᵁᵘᵤṳṵṷṹṻụủứừửữự"),
    ('v', "ᵛᵥṽṿ"),
    ('w', "ŵʷᵂẁẃẅẇẉẘ"),
    ('x', "ˣẋẍ"),
    ('y', "ýÿŷȳʸẏẙỳỵỷỹ"),
    ('z', "źżžᶻẑẓẕ"),
    ('æ', "ǣǽ"),
    ('ø', "ǿ"),
    ('ſ', "ẛ"),
    ('ʒ', "ǯ"),
    ('α', "άἀἁἂἃἄἅἆἇὰάᾀᾁᾂᾃᾄᾅᾆᾇᾰᾱᾲᾳᾴᾶᾷ"),
    ('ε', "έἐἑἒἓἔἕὲέ"),
    ('η', "ήἠἡἢἣἤἥἦἧὴήᾐᾑᾒᾓᾔᾕᾖᾗῂῃῄῆῇ"),
    ('ι', "ΐίϊἰἱἲἳἴἵἶἷὶίιῐῑῒΐῖῗ"),
    ('ο', "όὀὁὂὃὄὅὸό"),
    ('ρ', "ῤῥ"),
    ('υ', "ΰϋύὐὑὒὓὔὕὖὗὺύῠῡῢΰῦῧ"),
    ('ω', "ώὠὡὢὣὤὥὦὧὼώᾠᾡᾢᾣᾤᾥᾦᾧῲῳῴῶῷ"),
    ('ϒ', "ϓϔ"),
    ('а', "ӑӓ"),
    ('г', "ѓ"),
    ('е', "ѐёӗ"),
    ('ж', "ӂӝ"),
    ('з', "ӟ"),
    ('и', "ѝӣӥ"),
    ('к', "ќ"),
    ('о', "ӧ"),
    ('у', "ўӯӱӳ"),
    ('ч', "ӵ"),
    ('ы', "ӹ"),
    ('э', "ӭ"),
    ('і', "ї"),
    ('ѵ', "ѷ"),
    ('ә', "ӛ"),
    ('ө', "ӫ"),
];

/// A letter without its accent, in lower case.
fn plain(c: char) -> char {
    let mut lower = c.to_lowercase();
    // (One that is two in lower case stays as it is, so that the places in a text stay the same.)
    let c = match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        (Some(l), Some('\u{307}')) => l,
        _ => c,
    };
    if c < '\u{c0}' {
        return c;
    }
    ACCENTED
        .iter()
        .find(|(_, all)| all.contains(c))
        .map_or(c, |(base, _)| *base)
}

/// The text with no accents, in lower case, as many characters long as it was.
pub fn folded(text: &str) -> String {
    text.chars().map(plain).collect()
}

/// Where `query` is in `text`: from, to, counted in characters. `None` for an empty one too.
pub fn found(text: &str, query: &str) -> Option<(usize, usize)> {
    let wanted: Vec<char> = query.trim().chars().map(plain).collect();
    let all: Vec<char> = text.chars().map(plain).collect();
    if wanted.is_empty() {
        return None;
    }
    let at = all.windows(wanted.len()).position(|w| w == wanted)?;
    Some((at, at + wanted.len()))
}

/// Letters typed one after the other, half a second apart at most.
#[derive(Clone, Debug, Default)]
pub struct TypeAhead {
    typed: String,
    last: Option<char>,
    /// The same letter over and over.
    same: bool,
    at: f64,
}

/// How long the next letter may take (seconds).
const PAUSE: f64 = 0.5;

impl TypeAhead {
    /// Whether letters are still being put together: a space is then one of them.
    pub fn busy(&self, now: f64) -> bool {
        !self.typed.is_empty() && now - self.at < PAUSE
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// A letter was typed at `now`. The place among `names` it leads to, looking from `here` on and round: the same
    /// letter again goes on to the next that begins with it, unless something begins with both.
    pub fn find(
        &mut self,
        letter: char,
        now: f64,
        here: Option<usize>,
        names: &[String],
    ) -> Option<usize> {
        if !self.busy(now) {
            self.clear();
        }
        if letter == ' ' && self.typed.is_empty() {
            return None;
        }
        self.at = now;
        let c = plain(letter);
        self.same = self.last == Some(c) && (self.same || self.typed.chars().count() == 1);
        self.last = Some(c);
        self.typed.push(c);
        let n = names.len();
        let look = |what: &str, from: usize| {
            (0..n)
                .map(|i| (from + i) % n)
                .find(|&i| folded(&names[i]).trim().starts_with(what))
        };
        let (here, next) = (here.unwrap_or(0), here.map_or(0, |i| i + 1));
        if self.same {
            return look(&self.typed, here).or_else(|| look(&c.to_string(), next));
        }
        let one = self.typed.chars().count() == 1;
        look(&self.typed, if one { next } else { here })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_and_accents_do_not_count() {
        assert_eq!(folded("\u{130}zmir, T\u{fc}rkiye"), "izmir, turkiye");
        assert_eq!(found("M\u{e9}decine", "ED"), Some((1, 3)));
        assert_eq!(found("banana", " an "), Some((1, 3)));
        assert_eq!((found("banana", " "), found("", "a")), (None, None));
    }

    #[test]
    fn the_same_letter_goes_on_and_others_narrow() {
        let names: Vec<String> = ["Ankara", "Aswan", "Cairo", "Asyut"]
            .map(String::from)
            .into();
        let mut t = TypeAhead::default();
        assert_eq!(t.find('a', 0.0, Some(0), &names), Some(1));
        assert_eq!(t.find('a', 0.2, Some(1), &names), Some(3));
        assert_eq!(t.find('A', 0.4, Some(3), &names), Some(0));
        // (After the pause a new word begins.)
        assert_eq!(t.find('a', 2.0, Some(0), &names), Some(1));
        assert_eq!(t.find('s', 2.1, Some(1), &names), Some(1));
        assert_eq!(t.find('y', 2.2, Some(1), &names), Some(3));
        assert_eq!(t.find('q', 2.3, Some(3), &names), None);
        assert_eq!(t.find(' ', 9.0, None, &names), None);
        assert_eq!(t.find('a', 9.0, None, &[]), None);
    }
}
