//! Finding text by what was typed, as the original leaves it to UI SDK (its `fold`, `matches` and type-ahead): letters
//! count as the same whatever their case and their accents, and letters typed one after the other look for what begins
//! with them. Rewritten in Rust from `@ui-sdk/core` 0.1.0-beta.13 (Copyright 2026 Vercel, Inc., Apache-2.0: see
//! `LICENSE-APACHE`).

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

/// What Unicode takes these letters apart into (NFKD) once the marks above and below letters (U+0300 to U+036F) are
/// left out, in lower case. Korean syllables and full-width letters are worked out in [`bare`].
#[rustfmt::skip]
const DECOMPOSED: &[(&str, &str)] = &[
    (" ", "¨¯´¸˘˙˚˛˜˝ͺ΄΅᾽᾿῀῁῍῎῏῝῞῟῭΅´῾"),
    (" ゙", "゛"),
    (" ゚", "゜"),
    ("(", "⁽₍"),
    (")", "⁾₎"),
    ("+", "⁺₊"),
    ("0", "⁰₀"),
    ("1", "¹₁"),
    ("1⁄2", "½"),
    ("1⁄4", "¼"),
    ("2", "²₂"),
    ("3", "³₃"),
    ("3⁄4", "¾"),
    ("4", "⁴₄"),
    ("5", "⁵₅"),
    ("6", "⁶₆"),
    ("7", "⁷₇"),
    ("8", "⁸₈"),
    ("9", "⁹₉"),
    (";", ";"),
    ("=", "⁼₌"),
    ("`", "`"),
    ("a", "ªàáâãäåāăąǎǟǡǻȁȃȧᴬᵃḁạảấầẩẫậắằẳẵặₐ"),
    ("a/c", "℀"),
    ("a/s", "℁"),
    ("aʾ", "ẚ"),
    ("b", "ᴮᵇḃḅḇℬ"),
    ("c", "çćĉċčᶜḉℂℭ"),
    ("c/o", "℅"),
    ("c/u", "℆"),
    ("d", "ďᴰᵈḋḍḏḑḓⅅⅆ"),
    ("dz", "ǆǳ"),
    ("e", "èéêëēĕėęěȅȇȩᴱᵉḕḗḙḛḝẹẻẽếềểễệₑℯℰⅇ"),
    ("f", "ᶠḟℱ"),
    ("fax", "℻"),
    ("ff", "ﬀ"),
    ("ffi", "ﬃ"),
    ("ffl", "ﬄ"),
    ("fi", "ﬁ"),
    ("fl", "ﬂ"),
    ("g", "ĝğġģǧǵᴳᵍḡℊ"),
    ("h", "ĥȟʰᴴḣḥḧḩḫẖₕℋℌℍℎ"),
    ("i", "ìíîïĩīĭįıǐȉȋᴵᵢḭḯỉịⁱℐℑℹⅈ"),
    ("ij", "ĳ"),
    ("j", "ĵǰʲᴶⅉ"),
    ("k", "ķǩᴷᵏḱḳḵₖ"),
    ("l", "ĺļľˡᴸḷḹḻḽₗℒℓ"),
    ("lj", "ǉ"),
    ("l·", "ŀ"),
    ("m", "ᴹᵐḿṁṃₘℳ"),
    ("n", "ñńņňǹᴺṅṇṉṋⁿₙℕ"),
    ("nj", "ǌ"),
    ("no", "№"),
    ("o", "ºòóôõöōŏőơǒǫǭȍȏȫȭȯȱᴼᵒṍṏṑṓọỏốồổỗộớờởỡợₒℴ"),
    ("p", "ᴾᵖṕṗₚℙ"),
    ("q", "ℚ"),
    ("r", "ŕŗřȑȓʳᴿᵣṙṛṝṟℛℜℝ"),
    ("s", "śŝşšſșˢṡṣṥṧṩẛₛ"),
    ("sm", "℠"),
    ("st", "ﬅﬆ"),
    ("t", "ţťțᵀᵗṫṭṯṱẗₜ"),
    ("tel", "℡"),
    ("tm", "™"),
    ("u", "ùúûüũūŭůűųưǔǖǘǚǜȕȗᵁᵘᵤṳṵṷṹṻụủứừửữự"),
    ("v", "ᵛᵥṽṿ"),
    ("w", "ŵʷᵂẁẃẅẇẉẘ"),
    ("x", "ˣẋẍₓ"),
    ("y", "ýÿŷȳʸẏẙỳỵỷỹ"),
    ("z", "źżžᶻẑẓẕℤℨ"),
    ("°c", "℃"),
    ("°f", "℉"),
    ("·", "·"),
    ("æ", "ǣǽᴭ"),
    ("ð", "ᶞ"),
    ("ø", "ǿ"),
    ("ħ", "ℏ"),
    ("ŋ", "ᵑ"),
    ("ƫ", "ᶵ"),
    ("ǝ", "ᴲ"),
    ("ȣ", "ᴽ"),
    ("ɐ", "ᵄ"),
    ("ɑ", "ᵅ"),
    ("ɒ", "ᶛ"),
    ("ɔ", "ᵓ"),
    ("ɕ", "ᶝ"),
    ("ə", "ᵊₔ"),
    ("ɛ", "ᵋℇ"),
    ("ɜ", "ᵌᶟ"),
    ("ɟ", "ᶡ"),
    ("ɡ", "ᶢ"),
    ("ɣ", "ˠ"),
    ("ɥ", "ᶣ"),
    ("ɦ", "ʱ"),
    ("ɨ", "ᶤ"),
    ("ɩ", "ᶥ"),
    ("ɪ", "ᶦ"),
    ("ɭ", "ᶩ"),
    ("ɯ", "ᵚ"),
    ("ɰ", "ᶭ"),
    ("ɱ", "ᶬ"),
    ("ɲ", "ᶮ"),
    ("ɳ", "ᶯ"),
    ("ɴ", "ᶰ"),
    ("ɵ", "ᶱ"),
    ("ɸ", "ᶲ"),
    ("ɹ", "ʴ"),
    ("ɻ", "ʵ"),
    ("ʁ", "ʶ"),
    ("ʂ", "ᶳ"),
    ("ʃ", "ᶴ"),
    ("ʉ", "ᶶ"),
    ("ʊ", "ᶷ"),
    ("ʋ", "ᶹ"),
    ("ʌ", "ᶺ"),
    ("ʐ", "ᶼ"),
    ("ʑ", "ᶽ"),
    ("ʒ", "ǯᶾ"),
    ("ʕ", "ˤ"),
    ("ʝ", "ᶨ"),
    ("ʟ", "ᶫ"),
    ("ʹ", "ʹ"),
    ("ʼn", "ŉ"),
    ("α", "άἀἁἂἃἄἅἆἇὰάᾀᾁᾂᾃᾄᾅᾆᾇᾰᾱᾲᾳᾴᾶᾷ"),
    ("β", "ϐᵝᵦ"),
    ("γ", "ᵞᵧℽℾ"),
    ("δ", "ᵟ"),
    ("ε", "έϵἐἑἒἓἔἕὲέ"),
    ("η", "ήἠἡἢἣἤἥἦἧὴήᾐᾑᾒᾓᾔᾕᾖᾗῂῃῄῆῇ"),
    ("θ", "ϑᶿ"),
    ("ι", "ΐίϊἰἱἲἳἴἵἶἷὶίιῐῑῒΐῖῗ"),
    ("κ", "ϰ"),
    ("μ", "µ"),
    ("ο", "όὀὁὂὃὄὅὸό"),
    ("π", "ϖℼℿ"),
    ("ρ", "ϱᵨῤῥ"),
    ("ς", "ϲ"),
    ("σ", "Ϲ"),
    ("υ", "ΰϋύϒϓϔὐὑὒὓὔὕὖὗὺύῠῡῢΰῦῧ"),
    ("φ", "ϕᵠᵩ"),
    ("χ", "ᵡᵪ"),
    ("ω", "ώὠὡὢὣὤὥὦὧὼώᾠᾡᾢᾣᾤᾥᾦᾧῲῳῴῶῷ"),
    ("а", "ӑӓ"),
    ("г", "ѓ"),
    ("е", "ѐёӗ"),
    ("ж", "ӂӝ"),
    ("з", "ӟ"),
    ("и", "йѝӣӥ"),
    ("к", "ќ"),
    ("н", "ᵸ"),
    ("о", "ӧ"),
    ("у", "ўӯӱӳ"),
    ("ч", "ӵ"),
    ("ы", "ӹ"),
    ("э", "ӭ"),
    ("і", "ї"),
    ("ѵ", "ѷ"),
    ("ә", "ӛ"),
    ("ө", "ӫ"),
    ("եւ", "և"),
    ("א", "ℵ"),
    ("ב", "ℶ"),
    ("ג", "ℷ"),
    ("ד", "ℸ"),
    ("آ", "آ"),
    ("أ", "أ"),
    ("إ", "إ"),
    ("اٴ", "ٵ"),
    ("ؤ", "ؤ"),
    ("وٴ", "ٶ"),
    ("ئ", "ئ"),
    ("يٴ", "ٸ"),
    ("ۂ", "ۂ"),
    ("ۇٴ", "ٷ"),
    ("ۓ", "ۓ"),
    ("ۀ", "ۀ"),
    ("क़", "क़"),
    ("ख़", "ख़"),
    ("ग़", "ग़"),
    ("ज़", "ज़"),
    ("ड़", "ड़"),
    ("ढ़", "ढ़"),
    ("ऩ", "ऩ"),
    ("फ़", "फ़"),
    ("य़", "य़"),
    ("ऱ", "ऱ"),
    ("ऴ", "ऴ"),
    ("ড়", "ড়"),
    ("ঢ়", "ঢ়"),
    ("য়", "য়"),
    ("ਖ਼", "ਖ਼"),
    ("ਗ਼", "ਗ਼"),
    ("ਜ਼", "ਜ਼"),
    ("ਫ਼", "ਫ਼"),
    ("ਲ਼", "ਲ਼"),
    ("ਸ਼", "ਸ਼"),
    ("ଡ଼", "ଡ଼"),
    ("ଢ଼", "ଢ଼"),
    ("ஔ", "ஔ"),
    ("ํา", "ำ"),
    ("ຫນ", "ໜ"),
    ("ຫມ", "ໝ"),
    ("ໍາ", "ຳ"),
    ("་", "༌"),
    ("ཀྵ", "ཀྵ"),
    ("གྷ", "གྷ"),
    ("ཌྷ", "ཌྷ"),
    ("དྷ", "དྷ"),
    ("བྷ", "བྷ"),
    ("ཛྷ", "ཛྷ"),
    ("ဦ", "ဦ"),
    ("ნ", "ჼ"),
    ("ᬆ", "ᬆ"),
    ("ᬈ", "ᬈ"),
    ("ᬊ", "ᬊ"),
    ("ᬌ", "ᬌ"),
    ("ᬎ", "ᬎ"),
    ("ᬒ", "ᬒ"),
    ("ᴂ", "ᵆ"),
    ("ᴖ", "ᵔ"),
    ("ᴗ", "ᵕ"),
    ("ᴜ", "ᶸ"),
    ("ᴝ", "ᵙ"),
    ("ᴥ", "ᵜ"),
    ("ᵻ", "ᶧ"),
    ("ᶅ", "ᶪ"),
    ("∑", "⅀"),
    ("−", "⁻₋"),
    ("⦅", "｟"),
    ("⦆", "｠"),
    ("、", "､"),
    ("。", "｡"),
    ("「", "｢"),
    ("」", "｣"),
    ("ゔ", "ゔ"),
    ("が", "が"),
    ("ぎ", "ぎ"),
    ("ぐ", "ぐ"),
    ("げ", "げ"),
    ("ご", "ご"),
    ("ざ", "ざ"),
    ("じ", "じ"),
    ("ず", "ず"),
    ("ぜ", "ぜ"),
    ("ぞ", "ぞ"),
    ("だ", "だ"),
    ("ぢ", "ぢ"),
    ("づ", "づ"),
    ("で", "で"),
    ("ど", "ど"),
    ("ば", "ば"),
    ("ぱ", "ぱ"),
    ("び", "び"),
    ("ぴ", "ぴ"),
    ("ぶ", "ぶ"),
    ("ぷ", "ぷ"),
    ("べ", "べ"),
    ("ぺ", "ぺ"),
    ("ぼ", "ぼ"),
    ("ぽ", "ぽ"),
    ("より", "ゟ"),
    ("゙", "ﾞ"),
    ("゚", "ﾟ"),
    ("ゞ", "ゞ"),
    ("ァ", "ｧ"),
    ("ア", "ｱ"),
    ("ィ", "ｨ"),
    ("イ", "ｲ"),
    ("ゥ", "ｩ"),
    ("ウ", "ｳ"),
    ("ヴ", "ヴ"),
    ("ェ", "ｪ"),
    ("エ", "ｴ"),
    ("ォ", "ｫ"),
    ("オ", "ｵ"),
    ("カ", "ｶ"),
    ("ガ", "ガ"),
    ("キ", "ｷ"),
    ("ギ", "ギ"),
    ("ク", "ｸ"),
    ("グ", "グ"),
    ("ケ", "ｹ"),
    ("ゲ", "ゲ"),
    ("コ", "ｺ"),
    ("ゴ", "ゴ"),
    ("コト", "ヿ"),
    ("サ", "ｻ"),
    ("ザ", "ザ"),
    ("シ", "ｼ"),
    ("ジ", "ジ"),
    ("ス", "ｽ"),
    ("ズ", "ズ"),
    ("セ", "ｾ"),
    ("ゼ", "ゼ"),
    ("ソ", "ｿ"),
    ("ゾ", "ゾ"),
    ("タ", "ﾀ"),
    ("ダ", "ダ"),
    ("チ", "ﾁ"),
    ("ヂ", "ヂ"),
    ("ッ", "ｯ"),
    ("ツ", "ﾂ"),
    ("ヅ", "ヅ"),
    ("テ", "ﾃ"),
    ("デ", "デ"),
    ("ト", "ﾄ"),
    ("ド", "ド"),
    ("ナ", "ﾅ"),
    ("ニ", "ﾆ"),
    ("ヌ", "ﾇ"),
    ("ネ", "ﾈ"),
    ("ノ", "ﾉ"),
    ("ハ", "ﾊ"),
    ("バ", "バ"),
    ("パ", "パ"),
    ("ヒ", "ﾋ"),
    ("ビ", "ビ"),
    ("ピ", "ピ"),
    ("フ", "ﾌ"),
    ("ブ", "ブ"),
    ("プ", "プ"),
    ("ヘ", "ﾍ"),
    ("ベ", "ベ"),
    ("ペ", "ペ"),
    ("ホ", "ﾎ"),
    ("ボ", "ボ"),
    ("ポ", "ポ"),
    ("マ", "ﾏ"),
    ("ミ", "ﾐ"),
    ("ム", "ﾑ"),
    ("メ", "ﾒ"),
    ("モ", "ﾓ"),
    ("ャ", "ｬ"),
    ("ヤ", "ﾔ"),
    ("ュ", "ｭ"),
    ("ユ", "ﾕ"),
    ("ョ", "ｮ"),
    ("ヨ", "ﾖ"),
    ("ラ", "ﾗ"),
    ("リ", "ﾘ"),
    ("ル", "ﾙ"),
    ("レ", "ﾚ"),
    ("ロ", "ﾛ"),
    ("ワ", "ﾜ"),
    ("ヷ", "ヷ"),
    ("ヸ", "ヸ"),
    ("ヹ", "ヹ"),
    ("ヲ", "ｦ"),
    ("ヺ", "ヺ"),
    ("ン", "ﾝ"),
    ("・", "･"),
    ("ー", "ｰ"),
    ("ヾ", "ヾ"),
];

/// Text as GlassSearch compares it (its `fold`): compatible letters are the same, accents and case do not count, and a
/// dotless i is an i.
pub fn bare(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{300}'..='\u{36f}' => {}
            // (Full-width letters stand in the order of ASCII.)
            '\u{ff01}'..='\u{ff5e}' => out.extend(char::from_u32(c as u32 - 0xfee0)),
            '\u{ac00}'..='\u{d7a3}' => {
                let n = c as u32 - 0xac00;
                let end = n % 28;
                let parts = [0x1100 + n / 588, 0x1161 + n % 588 / 28, 0x11a7 + end];
                let parts = &parts[..if end > 0 { 3 } else { 2 }];
                out.extend(parts.iter().filter_map(|&p| char::from_u32(p)));
            }
            _ => {
                let low = c.to_lowercase().next().unwrap_or(c);
                let apart = |c: char| DECOMPOSED.iter().find(|(_, from)| from.contains(c));
                match apart(c).or_else(|| apart(low)).filter(|_| !c.is_ascii()) {
                    Some((to, _)) => out.push_str(to),
                    None => out.push(c),
                }
            }
        }
    }
    let low = out.to_lowercase();
    if low.contains('\u{307}') {
        return low.replace('\u{307}', "");
    }
    low
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searching_takes_letters_apart() {
        for (from, to) in [
            ("\u{15e}ik\u{e2}yet", "sikayet"),
            ("\u{130}zm\u{130}R \u{131}", "izmir i"),
            ("\u{d6}\u{1ed6} \u{fb01}n \u{ff21}\u{ff01}", "oo fin a!"),
            (
                "E\u{301}\u{39f}\u{394}\u{39f}\u{3a3}",
                "e\u{3bf}\u{3b4}\u{3bf}\u{3c2}",
            ),
            ("stra\u{df}e \u{f8}", "stra\u{df}e \u{f8}"),
        ] {
            assert_eq!(bare(from), to);
        }
        assert!(bare("\u{d55c}").starts_with(&bare("\u{d558}")));
    }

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
