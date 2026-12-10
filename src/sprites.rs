use std::collections::HashMap;

use crate::data::UI_FG;

pub(crate) const VILLAGERS: [(&str, &[&str]); 10] = [
    (
        "villager_farmer",
        &[
            "..yb..", ".yyyy.", "..nt..", ".eelt.", ".nue..", "..ûu..", "..n.n.",
        ],
    ),
    (
        "villager_shepherd",
        &[
            "..zz.bb", ".zeet.n", ".zeţ..b", "..zz.tn", ".zzze.b", ".eeez.n", "..n.n.n",
        ],
    ),
    (
        "villager_baker",
        &[
            ".www..", ".ŵwww.", "..ŵŵ..", "..ţt..", ".twŵt.", "..ŵw..", "..n.n.",
        ],
    ),
    (
        "villager_porter",
        &[
            "..nn...", "..bt...", ".iřt.b.", ".iirtyb", "..ř.byb", "..dd.nn", "..n.n..",
        ],
    ),
    (
        "villager_smith",
        &[
            "..kk...", "..Oţ...", ".dQdd..", ".tBBO..", "..BBA..", "..QBA..", "..k.k..",
        ],
    ),
    (
        "villager_fisher",
        &[
            "..uu...",
            ".ûuuu..",
            "..nt...",
            ".hHx..b",
            ".tuh.tb",
            "..ûû..b",
            "..n.n.b",
        ],
    ),
    (
        "villager_elder",
        &[
            "..ŵg...",
            ".gţt...",
            ".pρp...",
            ".ppρ.tn",
            ".ρpρ..b",
            ".ρρρ..n",
            "..n.n.n",
        ],
    ),
    (
        "villager_woodcutter",
        &[
            "..ři...", "..nt...", ".bnnnb.", ".ynnbt.", "..eê...", "..dd...", "..n.n..",
        ],
    ),
    (
        "villager_potter",
        &[
            "..QQ...", "..Ot...", ".zze.n.", ".tzetob", "..Deobn", "..DD.n.", "..n.n..",
        ],
    ),
    (
        "villager_messenger",
        &[
            "...r..", ".rrř..", "..ţt..", ".uynu.", ".tunb.", "..ûnb.", "..n.n.",
        ],
    ),
];

// Leafless trees and low stumps for the D map tile.
pub(crate) const DEAD_TREES: [(&str, &[&str]); 8] = [
    (
        "dead_fork",
        &[
            "....Q.....b...",
            ".n..nQ....n...",
            ".n...n...nQ..Q",
            "..nQ.bQ..n..n.",
            "...nnQn.bnñn..",
            "Q....bQbnQ....",
            ".nnn..bnnñ....",
            "....nnbnñ.....",
            "......nQñ.....",
            ".....bnQñ.....",
            "....nbQññQ....",
            "..-nQññ--ñQ-..",
        ],
    ),
    (
        "dead_crook",
        &[
            ".......bnQ...",
            ".....bnQ..nQ.",
            "....bnQ....Q.",
            ".n..nQ.......",
            ".nQ.bQ......n",
            "..nQbn....nn.",
            "...nnQ...nñ..",
            "....bnnnQ....",
            ".....bnQñ....",
            ".....nQñ.....",
            "...bnnññ.....",
            ".-nQññ-ññ-...",
        ],
    ),
    (
        "dead_split",
        &[
            "....n......Q",
            ".Q..b....n.Q",
            "..n.nQ..Qn.n",
            "...nQn...bnQ",
            "....bnQ..nñ.",
            "n...nQñ.bQ..",
            ".nnQ.nQ.nñ..",
            "...nQbnQñ...",
            ".....bQnñ...",
            ".....bnQñ...",
            "....bnñQñ...",
            "..-nQñ-ññQ-.",
        ],
    ),
    (
        "dead_cinder",
        &[
            "......b.......",
            "......nQ.....n",
            "..n...bñ...bn.",
            "...n..nQ..nQ..",
            "....nn^ñ.nQ...",
            "nQ....bnnñ....",
            "..nnnQbnQ.....",
            ".....n(Qñ.....",
            "......(Q&.....",
            ".....nQ^&.....",
            "....nb(&ñQ....",
            "..-nQñ&--ññ-..",
        ],
    ),
    (
        "dead_hollow",
        &[
            ".....b....n..",
            ".Q...nQ...n..",
            "..nn.bn..nQ..",
            "....nnQ..n...",
            ".....bnQnñ...",
            ".n...bQnñ...Q",
            "..nQQnQñ.nnQ.",
            ".....(nñnQ...",
            "....(n&&Q....",
            "....n&.ñQ....",
            "...bn&.ññ....",
            ".-nQñ&-ññQ-..",
        ],
    ),
    (
        "dead_windswept",
        &[
            ".n......b....",
            "..nn.....nQ..",
            "....nnQ...n..",
            ".n....bnQ.bQ.",
            "..nn....nnnQ.",
            "....nnQ...bnñ",
            "......nnn^(nñ",
            ".........(nñ.",
            ".......b(^&..",
            "......n(^ñ...",
            "....nnnQ&ñQ..",
            "..-nQññ--ññ-.",
        ],
    ),
    (
        "dead_cut_stump",
        &["..bbb...", ".bnţbn..", "..nQññ..", "-nQñññQ-"],
    ),
    (
        "dead_split_stump",
        &[
            "..b...Q..",
            "..nb.(ñ..",
            "..nQ^ññ..",
            ".nQñ&QñQ.",
            "-Qñ--ññQ-",
        ],
    ),
];

// Palette

fn pal(ch: char) -> Option<u32> {
    match ch {
        '.' => None,
        'k' => Some(0x1b241f),
        'ĸ' => Some(0x101314),
        'a' => Some(0x2c3b38),
        'q' => Some(0x364c45),
        'x' => Some(0x567065),
        'ξ' => Some(0x42594f),
        'j' => Some(0x2d283c),
        'i' => Some(0xb34339),
        'w' => Some(0xf9ecd1),
        'ŵ' => Some(0xd5c8ae),
        'g' => Some(0xa09884),
        'ğ' => Some(0x73746c),
        'd' => Some(0x444b4b),
        'n' => Some(0x8c5b3b),
        'ñ' => Some(0x553a28),
        'b' => Some(0xbd8b57),
        't' => Some(0xe6b990),
        'ţ' => Some(0xbd8b69),
        'r' => Some(0xdc644a),
        'ř' => Some(0x81352e),
        'o' => Some(0xf2a04d),
        'y' => Some(0xe8bf63),
        'ÿ' => Some(0xf8e5ae),
        'l' => Some(0xaac967),
        'e' => Some(0x6d984f),
        'ê' => Some(0x3b5f36),
        'z' => Some(0x90a45c),
        'ž' => Some(0x657841),
        // Wall moss, from highlight to shadow.
        'ä' => Some(0x8ca866),
        'ë' => Some(0x5e7e4e),
        'ï' => Some(0x476542),
        // Tree and bush foliage uses cooler greens than the ground.
        'f' => Some(0x528456),
        ',' => Some(0x40734e),
        '-' => Some(0x32624a),
        '_' => Some(0x24473d),
        '\'' => Some(0x73a16a),
        'c' => Some(0x86d8dc),
        'ç' => Some(0x3a8a9e),
        'u' => Some(0x4f7ca2),
        'û' => Some(0x314b72),
        'p' => Some(0xa97bc4),
        'ρ' => Some(0x67448d),
        'm' => Some(0xd888a7),
        'v' => Some(0xead5f3),
        's' => Some(0xc2b49a),
        'š' => Some(0x867962),
        'A' => Some(0x845043),
        'B' => Some(0x543328),
        'D' => Some(0x704436),
        'F' => Some(0x59713f),
        'V' => Some(0xeec6a0),
        'O' => Some(0x945d45),
        'Q' => Some(0x824c37),
        'h' => Some(0x5793a5),
        'H' => Some(0x83c6d0),
        'M' => Some(0xa5c8e4),
        'J' => Some(0xd5a5e9),
        'I' => Some(0x6a8199),
        'L' => Some(0xa1b4bc),
        '%' => Some(0x6992a3),
        // emissive
        '1' => Some(0xf9d475),
        '2' => Some(0xa9efe8),
        '3' => Some(0xfa7859),
        '4' => Some(0xdfa7ef),
        '5' => Some(0xffaf5b),
        '6' => Some(0xfde6a0),
        '7' => Some(0x221e2d),
        '8' => Some(0x000000),
        '9' => Some(0x3e354d),
        '!' => Some(0x4c5536),
        '@' => Some(0x8abfe4),
        '#' => Some(0x3d462e),
        '$' => Some(0xb4a88a),
        '^' => Some(0x5d4333),
        '&' => Some(0x504a3b),
        '*' => Some(0xd8c2b4),
        '(' => Some(0x6b6150),
        ')' => Some(0xc88278),
        '+' => Some(0x98916f),
        ';' => Some(0x613c2f),
        '[' => Some(0xda9cb8),
        ']' => Some(0xa4668a),
        '{' => Some(0x4b435f),
        '}' => Some(0xf0e1d3),
        ':' => Some(0x8f5547),
        '?' => Some(UI_FG),
        '~' => Some(0xe7bdac),
        '=' => Some(0x653d2d),
        '<' => Some(0x58364e),
        '>' => Some(0x3d443c),
        '0' => Some(0x7f9560),
        'λ' => Some(0x49653e),
        'ψ' => Some(0x55774b),
        'ω' => Some(0x77584f),
        'δ' => Some(0x648859),
        'θ' => Some(0x455529),
        _ => {
            eprintln!("[sprite] unknown char '{}'", ch);
            None
        }
    }
}

fn dead_tree_pal(ch: char) -> Option<u32> {
    match ch {
        'n' => Some(0x845d43),
        'ñ' => Some(0x503b2c),
        'b' => Some(0xb48c63),
        'ţ' => Some(0xb58d71),
        'Q' => Some(0x794e3d),
        '-' => Some(0x39604c),
        '^' => Some(0x594437),
        '&' => Some(0x4f4a3e),
        '(' => Some(0x696154),
        _ => pal(ch),
    }
}

#[inline]
fn is_emissive(ch: char) -> bool {
    matches!(ch, '1' | '2' | '3' | '4' | '5' | '6')
}

// Colour helpers

#[inline]
pub fn night_tint(c: u32) -> u32 {
    let r = (((c >> 16) & 0xff) as f32 * 0.40) as u32;
    let g = (((c >> 8) & 0xff) as f32 * 0.48) as u32;
    let b = ((c & 0xff) as f32 * 0.78) as u32;
    (r << 16) | (g << 8) | b
}

#[inline]
pub fn flash_tint(c: u32) -> u32 {
    let r = ((c >> 16) & 0xff) as u32;
    let g = ((c >> 8) & 0xff) as u32;
    let b = (c & 0xff) as u32;
    let r2 = (r + (255 - r) * 3 / 4).min(255);
    let g2 = (g + (255 - g) * 3 / 4).min(255);
    let b2 = (b + (255 - b) * 3 / 4).min(255);
    (r2 << 16) | (g2 << 8) | b2
}

// Pixel

#[derive(Clone, Copy)]
pub struct Px {
    pub x: i16,
    pub y: i16,
    pub c: u32,
}

// Sprite

pub struct Sprite {
    pub nframes: usize,
    pub w: i32,
    pub h: i32,
    /// frames[fi] = raw pixel list (x, y, colour, emissive)
    frames: Vec<Vec<(i16, i16, u32, bool)>>,
    /// cache key: (frame, flip, night, flash) -> pixel list
    cache: HashMap<(usize, bool, bool, bool), Vec<Px>>,
}

impl Sprite {
    fn new(name: &'static str, raw_frames: &[&[&str]], palette: fn(char) -> Option<u32>) -> Self {
        let nframes = raw_frames.len();
        let w = raw_frames
            .iter()
            .flat_map(|f| f.iter())
            .map(|r| r.chars().count())
            .max()
            .unwrap_or(0) as i32;
        let h = raw_frames.iter().map(|f| f.len()).max().unwrap_or(0) as i32;

        let mut frames = Vec::with_capacity(nframes);
        for (fi, rows) in raw_frames.iter().enumerate() {
            let mut px: Vec<(i16, i16, u32, bool)> = Vec::new();
            let fh = rows.len() as i32;
            for (yi, row) in rows.iter().enumerate() {
                let y_off = (h - fh) + yi as i32;
                for (xi, ch) in row.chars().enumerate() {
                    if ch == '.' {
                        continue;
                    }
                    if let Some(col) = palette(ch) {
                        px.push((xi as i16, y_off as i16, col, is_emissive(ch)));
                    } else {
                        eprintln!("[sprite] {} frame {} unknown '{}'", name, fi, ch);
                    }
                }
            }
            frames.push(px);
        }
        Self {
            nframes,
            w,
            h,
            frames,
            cache: HashMap::new(),
        }
    }

    pub fn get(&mut self, frame: usize, flip: bool, night: bool, flash: bool) -> &[Px] {
        let key = (frame % self.nframes, flip, night, flash);
        self.cache.entry(key).or_insert_with(|| {
            let w = self.w as i16 - 1;
            let raw = &self.frames[key.0];
            raw.iter()
                .map(|&(x, y, c, emi)| {
                    let c2 = if flash {
                        flash_tint(c)
                    } else if night && !emi {
                        night_tint(c)
                    } else {
                        c
                    };
                    Px {
                        x: if flip { w - x } else { x },
                        y,
                        c: c2,
                    }
                })
                .collect()
        })
    }
}

// Raw sprite art

fn make_sprites() -> HashMap<&'static str, Sprite> {
    let rat_frame_a = &[".....[..", "..{{{]8.", "[[jjj{{[", "..jjjjj}", "..]..].."];
    let rat_frame_b = &["........", ".....[..", "..{{{]8.", "[[jjj{{[", "..]jj]j}"];
    let kikimora_frame_a = &[
        "........",
        "..<<<...",
        ".<<FiF..",
        ".<<Fθθ..",
        ".<F##...",
        ".<FF#F..",
        "..###...",
        "..j.j...",
    ];
    let kikimora_frame_b = &[
        "........",
        "..<<<...",
        ".<<FiF..",
        ".<<Fθθ..",
        ".<F##...",
        ".<FF#F..",
        "..###...",
        "...j....",
    ];
    let boar_frame_a = &[
        "........", "........", "....:...", "..;;:8..", ".DDDDDD?", ";DDDDD?~", ".D;;D;;.",
        "..;..;..",
    ];
    let boar_frame_b = &[
        "........", "....:...", "..;;:8..", ".DDDDDD?", ";DDDDD?~", ".D;;D;;.", "..;.....",
        "........",
    ];
    let boar_frame_c = &[
        "........", "....:...", "..;;:8..", ".DDDDDD?", ";DDDDD?~", ".D;;D;;.", ".....;..",
        "........",
    ];
    let wolf_frame_a = &[
        "........",
        "....a.a.",
        "....qqq.",
        "a...qixj",
        "aaqqqxxx",
        "qxxxxxx.",
        "x.ξ.x.ξ.",
        "x.ξ.x.ξ.",
    ];
    let wolf_frame_b = &[
        "........",
        "....a.a.",
        "....qqq.",
        "a...qixj",
        "aaqqqxxx",
        "qxxxxxx.",
        "x.ξ.x.ξ.",
        "x.ξ.....",
    ];
    let wolf_frame_c = &[
        "....a.a.",
        "....qqq.",
        "a...qixj",
        "aaqqqxxx",
        "qxxxxxx.",
        "x.ξ.x.ξ.",
        "........",
        "........",
    ];
    let wolf_frame_d = &[
        "....a.a.",
        "....qqq.",
        "a...qixj",
        "aaqqqxxx",
        "qxxxxxx.",
        "x.ξ.x.ξ.",
        "....x.ξ.",
        "........",
    ];
    let erymanthian_boar_frame_a = &[
        "...........",
        "......:....",
        "...D;;:D...",
        ".:DDDDDiD.~",
        ".:DDDDDDDD?",
        "DDDDDDDDD?~",
        ".;D;DDDD?~.",
        ".;D;;;D;D..",
        "..D.;.D.;..",
    ];
    let erymanthian_boar_frame_b = &[
        "...........",
        "......:....",
        "...D;;:D...",
        ".:DDDDDiD.~",
        ".:DDDDDDDD?",
        "DDDDDDDDD?~",
        ".;D;DDDD?~.",
        ".;D;;;D;D..",
        "..D.;......",
    ];
    let erymanthian_boar_frame_c = &[
        "......:....",
        "...D;;:D...",
        ".:DDDDDiD.~",
        ".:DDDDDDDD?",
        "DDDDDDDDD?~",
        ".;D;DDDD?~.",
        ".;D;;;D;D..",
        "...........",
        "...........",
    ];
    let erymanthian_boar_frame_d = &[
        "......:....",
        "...D;;:D...",
        ".:DDDDDiD.~",
        ".:DDDDDDDD?",
        "DDDDDDDDD?~",
        ".;D;DDDD?~.",
        ".;D;;;D;D..",
        "......D.;..",
        "...........",
    ];
    let brown_bear_frame_a = &[
        ".....=.=...",
        "..==DAA8D..",
        ".DAAADDDQQ8",
        "=DDDAADDDQD",
        ".==DDDD==<<",
        ".=D===D==..",
        "..D.=.D.=..",
        "..>.>.>.>..",
    ];
    let brown_bear_frame_b = &[
        ".....=.=...",
        "..==DAA8D..",
        ".DAAADDDQQ8",
        "=DDDAADDDQD",
        ".==DDDD==<<",
        ".=D===D==..",
        "..>.=.>.=..",
        "....>...>..",
    ];
    let brown_bear_frame_c = &[
        ".....=.=...",
        "..==DAA8D..",
        ".DAAADDDQQ8",
        "=DDDAADDDQD",
        ".==DDDD==<<",
        ".=D===D==..",
        "..D.=.D.=..",
        "..>.>.>.>..",
    ];
    let brown_bear_frame_d = &[
        ".....=.=...",
        "..==DAA8D..",
        ".DAAADDDQQ8",
        "=DDDAADDDQD",
        ".==DDDD==<<",
        ".=D===D==..",
        "..D.>.D.>..",
        "..>...>....",
    ];

    let ww_frame_a = &[
        "....7.7.", "....jjj.", "...7jij8", "..97jjjj", "7.9779..", "779jj9..", ".77jj7..",
        "..7..7..",
    ];
    let ww_frame_b = &[
        "....7.7.", "....jjj.", "...7jij8", "..97jjjj", "7.9779..", "779jj9..", ".77jj77.",
        "..7...7.",
    ];
    let ww_frame_c = &[
        "....7.7.", "....jjj.", "...7jij8", "..97jjjj", "7.9779..", "779jj9..", ".777j7..",
        "...7.7..",
    ];

    let draugr_frame_a = &[
        ".!!##...", "!#@$@#..", "###$$.^.", "#&###^*.", ".&((^**)", ".&(^$.i.", ".$^qq...",
        ".^qqq...", ".+..+...", ".+..+...",
    ];
    let draugr_frame_b = &[
        ".!!##...", "!#@$@#..", "###$$.^.", "#&###^*.", ".&((^**)", ".&(^$.i.", ".$^qq...",
        ".^qqq...", "..+.+...", "....+...",
    ];
    let draugr_frame_c = &[
        ".!!##...", "!#@$@#..", "###$$.^.", "#&###^*.", ".&((^**)", ".&(^$.i.", ".$^qq...",
        ".^qqq...", ".+..+...", ".+..+...",
    ];
    let draugr_frame_d = &[
        ".!!##...", "!#@$@#..", "###$$.^.", "#&###^*.", ".&((^**)", ".&(^$.i.", ".$^qq...",
        ".^qqq...", ".+...+..", ".+......",
    ];

    let mountain_troll_a = &[
        "...LL%..",
        "..L%%%L.",
        ".%ğ%IjLL",
        ".sL%Lg%L",
        ".LLIğdV.",
        "LLğd%LL.",
        "%ğbţnI..",
        "%LñQn...",
        ".%I.ğI..",
        "LL%.dII.",
    ];
    let mountain_troll_b = &[
        "...LL%..",
        "..L%%%L.",
        ".%ğ%IjLL",
        ".sL%Lg%L",
        ".LLIğdV.",
        ".L%ğ%LL.",
        ".L%ţnI..",
        ".L%Qn...",
        "..%IğI..",
        "..LL%...",
    ];
    let mountain_troll_c = &[
        "...LL%..",
        "..L%%%L.",
        ".%ğ%IjLL",
        ".sL%Lg%L",
        ".LLIğdV.",
        ".LLğ%LL.",
        ".I%Lbn..",
        "..nL%...",
        ".ğI.%I..",
        "dII.LL%.",
    ];
    let mountain_troll_d = &[
        "...LL%..",
        "..L%%%L.",
        ".%ğ%IjLL",
        ".sL%Lg%L",
        ".LLIğdV.",
        ".LLğ%LL.",
        ".%LţnI..",
        ".%LQn...",
        "..ğ%I...",
        "..dLL%..",
    ];

    let harpy_up = &[
        "L....AB.",
        "IL..BAVk",
        ".gIL.BtV",
        "..ğILbţ.",
        ".dğğbn..",
        "dğ..o.o.",
        "...y..y.",
    ];
    let harpy_level = &[
        ".....AB.",
        "....BAVk",
        "LLL..BtV",
        ".IILIbţ.",
        "dğğğbn..",
        "dğ..o.o.",
        "...y..y.",
    ];
    let harpy_down = &[
        ".....AB.",
        "....BAVk",
        ".....BtV",
        "...LIbţ.",
        "..LIbn..",
        ".LIğo.o.",
        ".I.y..y.",
    ];

    let banshee_frames = vec![
        vec![
            "....ILg.",
            "...Lgğ2.",
            ".gLLgŵkŵ",
            "dd.dLŵ..",
            "...dILIg",
            "..dILd..",
            ".dILd...",
            "d..d....",
        ],
        vec![
            "....ILg.",
            "..LLgğ2.",
            "gL.dgŵkŵ",
            "...dLŵ..",
            "...dILIg",
            "..dILd..",
            "dILLd...",
            "..dd....",
        ],
        vec![
            "....ILg.",
            "...Lgğ2.",
            "..LLgŵkŵ",
            "dg.dLŵ..",
            "...dILIg",
            "..dILd..",
            "..dLLd..",
            ".d..d...",
        ],
    ];

    let drake_wing_up = &[
        "............",
        ".řrrr.......",
        "..ooorr.....",
        "...řoor.rřř.",
        "....řorrryrr",
        "k.rrrrrrřrrr",
        "rrřrrrrr....",
        "...rřřřrr...",
        "..rr........",
    ];
    let drake_wing_fold = &[
        "............",
        "............",
        "..řrrr......",
        "...řoor.rřř.",
        "...řorrrryrr",
        "k.rrrrrrřrrr",
        "rrřrrrrr....",
        "...rřřřrr...",
        "..rr........",
    ];
    let drake_wing_down = &[
        "............",
        "............",
        "............",
        "..řřrr..rřř.",
        "....řřrrryrr",
        "k.rrrrrrřrrr",
        "rrřrrrrr....",
        "...rřřřrr...",
        "..rr........",
    ];
    let drake_frames = vec![
        drake_wing_up.to_vec(),
        drake_wing_fold.to_vec(),
        drake_wing_down.to_vec(),
        drake_wing_fold.to_vec(),
    ];

    let minotaur_frames = vec![
        vec![
            "...w......w.",
            "...ŵt.ñññtš.",
            "....tbnbnñk.",
            "...kññbbrnr.",
            "..ObOñnbţţţk",
            ".ObbODññţkţk",
            ".bnOObODññk.",
            ".nñObbnDñDn.",
            ".ñB.ñnnñ....",
            "...On...DD..",
            "..Onñ...Dñ..",
            "..kğdk..kdk.",
        ],
        vec![
            "...w......w.",
            "...ŵt.ñññtš.",
            "....tbnbnñk.",
            "...kññbbrnr.",
            "..ObOñnbţţţk",
            ".ObbODññţkţk",
            ".bnOObODññk.",
            ".nnñbbnDñDn.",
            "..ñBñnnñ....",
            "...On..DD...",
            "...Onñ.Dñ...",
            "...kğdkkdk..",
        ],
        vec![
            "............",
            "...w......w.",
            "...ŵt.ñññtš.",
            "....tbnbnñk.",
            "...kññbbrnr.",
            "..ObOñnbţţţk",
            ".ObbODññţkţk",
            ".bnOObODññk.",
            ".nnñbbnDñDn.",
            "..ñBnnññ....",
            "....kğdk....",
            "......kdk...",
        ],
        vec![
            "............",
            "...w......w.",
            "...ŵt.ñññtš.",
            "....tbnbnñk.",
            "...kññbbrnr.",
            "..ObOñnbţţţk",
            ".ObbODññţkţk",
            ".bnOObODññk.",
            ".nnñbbnDñDn.",
            "..ñBnOnñ....",
            ".....kğdk...",
            ".....kdk....",
        ],
        vec![
            "...w......w.",
            "...ŵt.ñññtš.",
            "....tbnbnñk.",
            "...kññbbrnr.",
            "..ObOñnbţţţk",
            ".ObbODññţkţk",
            ".bnOObODññk.",
            ".nnñbbnDñDn.",
            "..ñBñnnñ....",
            "...OnDD.....",
            ".....Onñ....",
            ".....kğdk...",
        ],
        vec![
            "...w......w.",
            "...ŵt.ñññtš.",
            "....tbnbnñk.",
            "...kññbbrnr.",
            "..ObOñnbţţţk",
            ".ObbODññţkţk",
            ".bnOObODññk.",
            ".nñObbnDñDn.",
            ".ñB.ñnnñ....",
            "...On.Dñ....",
            "....Onñdk...",
            "....kğdk....",
        ],
        vec![
            "............",
            "...w......w.",
            "...ŵt.ñññtš.",
            "....tbnbnñk.",
            "...kññbbrnr.",
            "..ObOñnbţţţk",
            ".ObbODññţkţk",
            ".bnOObODññk.",
            ".nñObbnDñDn.",
            ".ñB.ñnnDñ...",
            "...Onñ.kdk..",
            "...kğdk.....",
        ],
        vec![
            "............",
            "...w......w.",
            "...ŵt.ñññtš.",
            "....tbnbnñk.",
            "...kññbbrnr.",
            "..ObOñnbţţţk",
            ".ObbODññţkţk",
            ".bnOObODññk.",
            ".nñObbnDñDn.",
            ".ñB.ñnnñDD..",
            "..OOn...Dñ..",
            "..kğdk..kdk.",
        ],
    ];
    let hydra_frames = vec![
        vec![
            "............",
            ".ž..ž.......",
            ".ž3zž3z..ž..",
            "._ksř.s..ž3z",
            ".êž.êž..._ks",
            ".êž.êž..êž..",
            "..êžêž..êž..",
            "_.êžêžêêž...",
            "._êžz-êžž_..",
            "...êê__žž_..",
            "..._ž..._ž..",
            "...žs...žs..",
        ],
        vec![
            "....ž.......",
            ".ž..ž3z.....",
            ".ž3z_ks.ž...",
            "._ksêž..ž3z.",
            ".êž.êž..ř.s.",
            ".êž.êž.êž...",
            "..êžêž.êž...",
            "_.êžêžêžz...",
            "._êžz-êžž_..",
            "...êê__žž_..",
            "..._ž..._ž..",
            "...žs...žs..",
        ],
        vec![
            ".....ž......",
            ".....ž3z....",
            ".ž..._ksž...",
            ".ž3z.êž.ž3z.",
            "._ks.êž.ř.s.",
            ".êž..êžêž...",
            "..êž.êžêž...",
            "..êžêêêžz...",
            "_..žz-êžž_..",
            "._êêê__žž_..",
            "..._ž..._ž..",
            "...žs...žs..",
        ],
        vec![
            ".....ž......",
            ".....ž3zž...",
            ".ž..._ksž3z.",
            ".ž3z.êž._ks.",
            "._ks.êž.êž..",
            ".êž..êžêž...",
            "..êž.êžêž...",
            "..êžêêêžz...",
            "...žz-êžž_..",
            "__êêê__žž_..",
            "...žs.._ž...",
            ".......žs...",
        ],
        vec![
            ".....ž......",
            ".....ž3z.ž..",
            "ž...._ks.ž3z",
            "ž3z..êž.._ks",
            "ř.s..êž..êž.",
            "êž...êž.êž..",
            ".êž..êž.êž..",
            ".êžzêêžêž...",
            "...žz-êžž_..",
            "__êêê__žž_..",
            "...._ž._ž...",
            "....žs.žs...",
        ],
        vec![
            "............",
            ".....ž...ž..",
            "ž....ž3z.ž3z",
            "ž3z.._ks._ks",
            "ř.s..êž..êž.",
            "êž...êž.êž..",
            ".êž..êž.êž..",
            ".êžzêêžêž...",
            "_..žz-êžž_..",
            "._êêê__žž_..",
            "...._ž._ž...",
            "....žs.žs...",
        ],
        vec![
            "............",
            "ž....ž...ž..",
            "ž3z..ž3z.ž3z",
            "_ks.._ks._ks",
            "êž...êž..êž.",
            "êž...êž.êž..",
            ".êž..êž.êž..",
            ".êžzêêžêž...",
            "__êžz-êžž_..",
            "...êê__žž_..",
            "...._ž._ž...",
            "....žs.žs...",
        ],
        vec![
            "............",
            ".ž..ž.......",
            ".ž3zž3z..ž..",
            "._ksř.s..ž3z",
            ".êž.êž..._ks",
            ".êž.êž..êž..",
            "..êžêž..êž..",
            "_.êžêžêêž...",
            "._êžz-êžž_..",
            "...êê__žž_..",
            "..._ž..žs...",
            "...žs.......",
        ],
    ];
    let lich_frames = vec![
        vec![
            "....b.y.b...",
            "....nb4yb...",
            "....jsŵŵs...",
            "....jk4s4...",
            "..d.jgsks...",
            "..{dρjsŵ....",
            ".dρ{jρbyρ..4",
            ".{j{djb{j.ρv",
            "..g.jρb{jsg.",
            "...j{ρj{d...",
            "..j{ρj.{jd..",
            "..{j.j...{..",
        ],
        vec![
            "....b.y.b...",
            "....nb4yb...",
            "....jsŵŵs...",
            "....jk4s4...",
            "..d.jgsks...",
            "..{dρjsŵ....",
            ".dρ{jρbyρ.4.",
            ".{j{djb{j.ρv",
            "..g.jρb{jsg.",
            "...j{ρj{d...",
            "..j{ρj.{jd..",
            ".{j.j...{...",
        ],
        vec![
            "....b.y.b...",
            "....nb4yb...",
            "....jsŵŵs...",
            "....jk4s4...",
            "..d.jgsks...",
            "..{dρjsŵ..4.",
            ".dρ{jρbyρ.v.",
            ".{j{djb{jsg.",
            "..g.jρb{j...",
            "...j{ρj{d...",
            "...j{ρj.{jd.",
            ".{j.j...{...",
        ],
        vec![
            "............",
            "....b.y.b...",
            "....nb4yb...",
            "....jsŵŵs...",
            "....jk4s4...",
            "..d.jgsks..4",
            "..{dρjsŵ..v.",
            ".dρ{jρbyρsg.",
            ".{j{djb{j...",
            "..g.jρb{j...",
            "...j{ρj{{jd.",
            "..{j.j...{..",
        ],
        vec![
            "............",
            "....b.y.b...",
            "....nb4yb...",
            "....jsŵŵs...",
            "....jk4s4...",
            "..d.jgsks..4",
            "..{dρjsŵ..ρv",
            ".dρ{jρbyρsg.",
            ".{j{djb{j...",
            "..g.jρb{j...",
            "...jj{ρjd{jd",
            "..{j.j...{..",
        ],
        vec![
            "............",
            "....b.y.b...",
            "....nb4yb...",
            "....jsŵŵs...",
            "....jk4s4...",
            "..d.jgsks...",
            "..{dρjsŵ..4.",
            ".dρ{jρbyρ.ρv",
            ".{j{djb{jsg.",
            "..g.jρb{j...",
            "...jj{ρjd{jd",
            "...{j.j...{.",
        ],
        vec![
            "............",
            "....b.y.b...",
            "....nb4yb...",
            "....jsŵŵs...",
            "....jk4s4...",
            "..d.jgsks...",
            "..{dρjsŵ....",
            ".dρ{jρbyρ.4.",
            ".{j{djb{j.v.",
            "..g.jρb{jsg.",
            "...j{ρj{{jd.",
            "...{j.j...{.",
        ],
        vec![
            "....b.y.b...",
            "....nb4yb...",
            "....jsŵŵs...",
            "....jk4s4...",
            "..d.jgsks...",
            "..{dρjsŵ....",
            ".dρ{jρbyρ...",
            ".{j{djb{j..4",
            "..g.jρb{j.v.",
            "...j{ρj{dsg.",
            "..j{ρj.{jd..",
            "..{j.j...{..",
        ],
    ];

    let archer = &[
        ".jii....", ".j..V...", "AjBBFBBA", "AAAAAAAA", ".DDDDDD.", ".AB..DD.", ".A.DB.D.",
        ".AD..BD.", ".A....D.", ".j....j.",
    ];

    let archer_tier_2 = &[
        ".jiii...",
        ".jii....",
        ".j..V...",
        "DjñBFñBñ",
        "Dnnnnnnñ",
        ".DDDDDD.",
        ".ABBBBD.",
        ".ADDDDD.",
        ".AB..BD.",
        ".Añ..Bñ.",
        ".jj..jj.",
    ];

    let archer_tier_3 = &[
        ".jiii...",
        ".ji.....",
        ".j..V...",
        "gj.ši.šg",
        "sssgggss",
        ".šššššš.",
        ".ssgggs.",
        ".ggssgg.",
        ".gsggss.",
        ".ssgssg.",
        ".ššğğğš.",
    ];

    let catapult_ready = &[
        "........", "........", "........", "..D.....", "..D...ss", ".DDOOOQQ", "OOO.D...",
        "DDDDDDDD", "j....j..",
    ];
    let catapult_fired = &[
        "........", "........", "........", "..D...O.", "..D.OO..", ".DOO....", "OOD.D...",
        "DDDDDDDD", "j....j..",
    ];

    let catapult_tier_2_ready = &[
        ".........",
        ".........",
        ".........",
        "...A.....",
        "...A..sgs",
        "..Aωωω(((",
        "ωωω..A...",
        "AAAAAAAA.",
        ".j....j..",
    ];
    let catapult_tier_2_fired = &[
        ".....(.(.",
        ".....ωω..",
        ".....ω...",
        "...Aω....",
        "...ω.....",
        "..ω.A....",
        "ωω...A...",
        "AAAAAAAA.",
        ".j....j..",
    ];

    let catapult_tier_3_ready = &[
        "..........",
        "..........",
        "..........",
        "..........",
        ".......ŵg.",
        ".......ggω",
        "..šgšššωω.",
        ".ω(ω((....",
        ".ωšωωšωω(.",
        "&g&...&g&.",
        ".&.....&..",
    ];
    let catapult_tier_3_fired = &[
        ".....ω.ω..",
        ".....ωšω..",
        ".....š....",
        ".....š....",
        "....š.....",
        "...g......",
        "..(ω(.....",
        "..ω..(....",
        ".ωšωωšωω(.",
        "&g&...&g&.",
        ".&.....&..",
    ];

    let barracks = &[
        "........", "........", "........", "...ttb..", "..bbbbt.", "..tbbbb.", ".tjnbbbn",
        ".tjjnbbn", "bjjjnbnn", "njjjnn..",
    ];

    let barracks_tier_2 = &[
        "........",
        "........",
        ".ţbb....",
        "bnbnţbb.",
        "ñQñnnQnñ",
        ".nbQn5ñ.",
        ".bţbnñQ.",
        ".njjQbn.",
        ".bjjnbQ.",
        ".ñjjQññ.",
    ];

    let barracks_tier_3 = &[
        "..brrř..",
        "..nřř...",
        "sgn.s.gs",
        "šgššgšgğ",
        "dnn515ñd",
        ".sšbbğğ.",
        ".šbjjnš.",
        ".gbjjng.",
        ".šbjjnš.",
        "ššgssgğd",
    ];

    let defender_tier_1 = &[
        "..bb.....",
        ".nbbbn.n.",
        "..ñtñnbn.",
        "..ţtt.n..",
        ".δ00.tt..",
        ".0δ0ttn..",
        "..^.^.n..",
        ".ññ.ññ...",
    ];

    let defender_tier_2 = &[
        ".........",
        "...LLI..s",
        "..Iggğ..g",
        "...ñtñ..n",
        ".bbţtt..n",
        "bnnb%%.tn",
        "bgsb%Ittn",
        ".bb^^.^.n",
        "..^^..^^.",
    ];

    let defender_tier_3 = &[
        "....gg...",
        "...ğggğ..",
        "...ğţt..s",
        ".ğggtt..g",
        ".nAnQb.ğg",
        ".gğgAAnbt",
        ".nAnQQQ.n",
        "..Q^..^..",
        "..^^..^^.",
    ];

    let chapel = &[
        "...6....",
        "..ÿyy...",
        "...y....",
        "...ţA...",
        "..ţwsA..",
        ".ţwššsA.",
        "ţww16ssA",
        ".wsŵŵss.",
        ".wsBBsš.",
        ".wsBnšš.",
        "šssggššx",
    ];

    let chapel_tier_2 = &[
        "..6.....",
        ".ÿyy....",
        "..y.....",
        ".HhI....",
        "HhhIğ...",
        ".ŵ1šhhI.",
        ".wyšhIIğ",
        ".ŵŵsŵ2s.",
        ".wBnsçš.",
        ".sBDsgš.",
    ];

    let chapel_tier_3 = &[
        "....6....",
        "...ÿyy...",
        "....y....",
        "...HhI...",
        "..HhwûI..",
        ".Hhŵ2sûI.",
        "Hhh24cûûI",
        ".wŵsçsŵš.",
        ".wcŵBsçš.",
        ".wçDBBçš.",
        "šsŵgggsšğ",
    ];

    let gate = &[
        "ss....ss",
        "gğ....ğg",
        "ssssssss",
        "šššššššš",
        "ssšjjšss",
        "ggjjjjgg",
        "ššjjjjšš",
        "sšjjjjšs",
        "gšjjjjšg",
        "ğğjjjjğğ",
    ];

    let gatehouse = &[
        "ss..ss....ss..ss",
        "gğ..gğ....ğg..ğg",
        "ssssssssssssssss",
        "šššššššššššššššš",
        "sssšsssšsssšssss",
        "gggšgggšgggšgggg",
        "šššššššššššššššš",
        "sšsssšssssšsssšs",
        "gšgggšjjjjšgggšg",
        "šššššjjjjjjššššš",
        "sssšsjjjjjjsšsss",
        "gggšgjjjjjjgšggg",
        "šššššjjjjjjššššš",
        "sšsssjjjjjjsssšs",
        "gšgggjjjjjjgggšg",
        "ğğğğğjjjjjjğğğğğ",
    ];

    // Wall tiles use the shared stone palette and transparent edge pixels so
    // horizontal and vertical runs repeat without seams.
    let wall_h = &[
        "ss..ss..",
        "gğ..gğ..",
        "ssssssss",
        "sssšsssš",
        "gggšgggš",
        "šššššššš",
        "sšsssšss",
        "gšgggšgg",
        "ğğğğğğğğ",
    ];

    let wall_v = &[
        "ssššššss",
        "ssššššss",
        "gğššššgğ",
        "ğğššššğğ",
        "ssššššss",
        "ssššššss",
        "gğššššgğ",
        "ğğššššğğ",
    ];

    let wall_tower = &[
        "ss.ss.ss",
        "gğ.gğ.gğ",
        "ssssssss",
        "gggšgggš",
        "ğğğğğğğğ",
        "sšsjjšss",
        "gšgjjšgg",
        "šššjjššš",
        "sssšsssš",
        "gggšgggš",
        "šššššššš",
        "sšsssšss",
        "gšgggšgg",
        "šššššššš",
    ];
    let wall_moss_low = &[".....", ".ää..", "ëëïäë"];
    let wall_moss_tall = &["..ä..", ".äë..", "ëïëä."];
    let pine = &[
        "....,...",
        "...,,-..",
        "..f,__..",
        ".f,f-__.",
        "..f,__..",
        ".ff,___.",
        "ff,,____",
        ".-____-.",
        "...ñD...",
        "..-ññD-.",
    ];

    let oak = &[
        "..f,ff..",
        ".ff,f__.",
        "ff,ff___",
        "fff,____",
        ".ff,___.",
        ".-____-.",
        "...nñ...",
        "...ñD...",
        "..ññDD..",
        ".-ñññD-.",
    ];

    let rock = &[
        "...ss...",
        "..ssššğ.",
        ".ssššğξ.",
        "sššššξqž",
        ".xšğğξξF",
        "..qξξq..",
    ];
    let rock_round = &[
        "..sss...",
        ".sssššs.",
        "ssšğğğğğ",
        "ššğğξξğξ",
        ".xxξξqq.",
        "........",
    ];
    let rock_standing = &[
        "...ss...",
        "..sššs..",
        "..sšğğ..",
        ".sššğğ..",
        ".sšğğξ..",
        "sššğξξ..",
        "sšğğξq..",
        ".xξξq...",
    ];
    let rock_pebbles = &[
        ".ss.....",
        "sššğ..ss",
        "sšğξ.sšs",
        ".qq.šššs",
        "....šğğš",
        "....ξqq.",
    ];
    let rock_mossy = &[
        "...ff...",
        ".._-šs..",
        ".ssššğğ.",
        "šğğfšğğξ",
        "šf,f-ξ-q",
        ".e,___q.",
        "..____..",
    ];

    #[rustfmt::skip]
    let mushroom_fly_agaric = &[
        ".rrr.",
        "rŵrri",
        ".iti.",
        "..ŵ..",
    ];
    #[rustfmt::skip]
    let mushroom_inkcaps = &[
        ".ŵs.",
        ".šsg",
        "ššgg",
        "..ŵ.",
    ];
    #[rustfmt::skip]
    let mushroom_chanterelles = &[
        ".yoo.",
        "yoobb",
        "..t..",
        "..ţ..",
    ];
    #[rustfmt::skip]
    let mushroom_button = &[
        ".bb.",
        "tbbn",
        ".nt.",
        "..ŵ.",
    ];

    let bush = &[
        "..f..f..", ".ff.ff_.", "fff'f___", "ff,_____", ".-____-.", "..-__-..",
    ];

    let sheep_stand = &[
        "........",
        "..www...",
        ".wwŵww..",
        "wwŵwww9.",
        "ŵŵŵŵŵjjj",
        ".sŵsŵsjj",
        ".j..j...",
    ];
    let sheep_trot_a = &[
        "..www...",
        ".wwŵww..",
        "wwŵwww9.",
        "ŵŵŵŵŵjjj",
        ".sŵsŵsjj",
        "j....j..",
        "........",
    ];
    let sheep_trot_b = &[
        "..www...",
        ".wwŵww..",
        "wwŵwww9.",
        "ŵŵŵŵŵjjj",
        ".sŵsŵsjj",
        "..j.j...",
        "........",
    ];
    let sheep_graze_a = &[
        "........",
        "........",
        "..www...",
        "wwwŵww..",
        "ŵwŵwww9.",
        ".sŵsŵ9j9",
        ".j..j.jj",
    ];
    let sheep_graze_b = &[
        "........",
        "........",
        "..www...",
        "wwwŵww9.",
        "ŵwŵwwwj9",
        ".sŵsŵ9jj",
        ".j..j...",
    ];

    // Build frames
    let rat_frames = vec![rat_frame_a.to_vec(), rat_frame_b.to_vec()];
    let wolf_frames = vec![
        wolf_frame_a.to_vec(),
        wolf_frame_b.to_vec(),
        wolf_frame_c.to_vec(),
        wolf_frame_d.to_vec(),
    ];
    let boar_frames = vec![
        boar_frame_a.to_vec(),
        boar_frame_b.to_vec(),
        boar_frame_c.to_vec(),
    ];
    let erymanthian_boar_frames = vec![
        erymanthian_boar_frame_a.to_vec(),
        erymanthian_boar_frame_b.to_vec(),
        erymanthian_boar_frame_c.to_vec(),
        erymanthian_boar_frame_d.to_vec(),
    ];
    let brown_bear_frames = vec![
        brown_bear_frame_a.to_vec(),
        brown_bear_frame_b.to_vec(),
        brown_bear_frame_c.to_vec(),
        brown_bear_frame_d.to_vec(),
    ];
    let ww_frames = vec![
        ww_frame_a.to_vec(),
        ww_frame_b.to_vec(),
        ww_frame_a.to_vec(),
        ww_frame_c.to_vec(),
    ];
    let draugr_frames = vec![
        draugr_frame_a.to_vec(),
        draugr_frame_b.to_vec(),
        draugr_frame_c.to_vec(),
        draugr_frame_d.to_vec(),
    ];
    let troll_frames = vec![
        mountain_troll_a.to_vec(),
        mountain_troll_b.to_vec(),
        mountain_troll_c.to_vec(),
        mountain_troll_d.to_vec(),
    ];
    let sheep_frames = vec![
        sheep_stand.to_vec(),
        sheep_trot_a.to_vec(),
        sheep_stand.to_vec(),
        sheep_trot_b.to_vec(),
    ];

    // (helper removed)

    macro_rules! single {
        ($rows:expr) => {
            vec![$rows.to_vec()]
        };
    }
    macro_rules! two {
        ($a:expr, $b:expr) => {
            vec![$a.to_vec(), $b.to_vec()]
        };
    }

    fn make(name: &'static str, raw: Vec<Vec<&str>>) -> (&'static str, Sprite) {
        let frames_ref: Vec<Vec<&str>> = raw;
        let slices: Vec<&[&str]> = frames_ref.iter().map(|v| v.as_slice()).collect();
        (name, Sprite::new(name, &slices, pal))
    }

    fn gate_layer(name: &'static str, rows: &[&str], opening: bool) -> Sprite {
        let layer: Vec<String> = rows
            .iter()
            .map(|row| {
                row.chars()
                    .map(|ch| if (ch == 'j') == opening { ch } else { '.' })
                    .collect()
            })
            .collect();
        let rows: Vec<_> = layer.iter().map(String::as_str).collect();
        Sprite::new(name, &[&rows], pal)
    }

    let entries: Vec<(&'static str, Sprite)> = vec![
        make("rat", rat_frames),
        make("kikimora", two!(kikimora_frame_a, kikimora_frame_b)),
        make("wolf", wolf_frames),
        make("boar", boar_frames),
        make("erymanthian_boar", erymanthian_boar_frames),
        make("brown_bear", brown_bear_frames),
        make("werewolf", ww_frames),
        make("draugr", draugr_frames),
        make("troll", troll_frames),
        make(
            "harpy",
            vec![harpy_up.to_vec(), harpy_level.to_vec(), harpy_down.to_vec()],
        ),
        make("banshee", banshee_frames),
        make("drake", drake_frames),
        make("minotaur", minotaur_frames),
        make("hydra", hydra_frames),
        make("lich", lich_frames),
        make("archer", single!(archer)),
        make("archer_tier_2", single!(archer_tier_2)),
        make("archer_tier_3", single!(archer_tier_3)),
        make("catapult", two!(catapult_ready, catapult_fired)),
        make(
            "catapult_tier_2",
            two!(catapult_tier_2_ready, catapult_tier_2_fired),
        ),
        make(
            "catapult_tier_3",
            two!(catapult_tier_3_ready, catapult_tier_3_fired),
        ),
        make("barracks", single!(barracks)),
        make("barracks_tier_2", single!(barracks_tier_2)),
        make("barracks_tier_3", single!(barracks_tier_3)),
        make("defender_tier_1", single!(defender_tier_1)),
        make("defender_tier_2", single!(defender_tier_2)),
        make("defender_tier_3", single!(defender_tier_3)),
        make("chapel", single!(chapel)),
        make("chapel_tier_2", single!(chapel_tier_2)),
        make("chapel_tier_3", single!(chapel_tier_3)),
        make("gate", single!(gate)),
        ("gate_opening", gate_layer("gate_opening", gate, true)),
        ("gate_stone", gate_layer("gate_stone", gate, false)),
        make("gatehouse", single!(gatehouse)),
        make("castle", single!(gate)),
        make("wall_h", single!(wall_h)),
        make("wall_v", single!(wall_v)),
        make("wall_tower", single!(wall_tower)),
        make("wall_moss", two!(wall_moss_low, wall_moss_tall)),
        make(
            "tower_banner",
            vec![
                vec!["bţţţb", ".řir.", ".řir.", ".řir.", ".ř.i."],
                vec!["bţţţb", ".řir.", ".řir.", ".riř.", "..i.ř"],
                vec!["bţţţb", ".řir.", ".riř.", "..riř", "..i.ř"],
                vec!["bţţţb", ".řir.", ".riř.", ".řir.", ".ř.i."],
            ],
        ),
        make(
            "gate_pennant",
            vec![
                vec!["bţţb", ".ri.", ".ri.", ".iř.", "..ř."],
                vec!["bţţb", ".ri.", ".ri.", "..iř", "..ř."],
                vec!["bţţb", ".ri.", ".ir.", "..ri", "...ř"],
                vec!["bţţb", ".ri.", ".ir.", ".iř.", "..ř."],
            ],
        ),
        make("pine", single!(pine)),
        make("oak", single!(oak)),
        make("rock", single!(rock)),
        make("rock2", single!(rock_round)),
        make("rock3", single!(rock_standing)),
        make("rock4", single!(rock_pebbles)),
        make("rock5", single!(rock_mossy)),
        make("mushroom_fly_agaric", single!(mushroom_fly_agaric)),
        make("mushroom_inkcaps", single!(mushroom_inkcaps)),
        make("mushroom_chanterelles", single!(mushroom_chanterelles)),
        make("mushroom_button", single!(mushroom_button)),
        make("bush", single!(bush)),
        make("sheep", sheep_frames),
        make("sheep_graze", two!(sheep_graze_a, sheep_graze_b)),
    ];

    entries
        .into_iter()
        .chain(
            VILLAGERS
                .iter()
                .map(|&(name, rows)| (name, Sprite::new(name, &[rows], pal))),
        )
        .chain(
            DEAD_TREES
                .iter()
                .map(|&(name, rows)| (name, Sprite::new(name, &[rows], dead_tree_pal))),
        )
        .collect()
}

pub type SpriteMap = HashMap<&'static str, Sprite>;

pub fn load_all() -> SpriteMap {
    make_sprites()
}

#[cfg(test)]
mod tests {
    use super::{load_all, UI_FG};

    #[test]
    fn villagers_have_distinct_well_formed_sprites() {
        let mut art = std::collections::HashSet::new();
        let sprites = load_all();
        for (name, rows) in super::VILLAGERS {
            assert!(art.insert(rows));
            assert!(sprites.contains_key(name));
            assert!(rows
                .iter()
                .all(|r| r.chars().count() == rows[0].chars().count()
                    && r.chars().all(|c| c == '.' || super::pal(c).is_some())));
        }
    }

    #[test]
    fn rat_matches_reference_texture_and_has_a_two_frame_walk_cycle() {
        let mut sprites = load_all();
        let rat = sprites.get_mut("rat").unwrap();

        assert_eq!((rat.w, rat.h), (8, 5));
        assert_eq!(rat.nframes, 2);

        let frames: Vec<Vec<_>> = (0..rat.nframes)
            .map(|frame| {
                rat.get(frame, false, false, false)
                    .iter()
                    .map(|px| (px.x, px.y, px.c))
                    .collect()
            })
            .collect();
        assert!(frames.windows(2).all(|pair| pair[0] != pair[1]));
        for color in [0xda9cb8, 0xa4668a, 0x4b435f, 0x2d283c, 0xf0e1d3, 0x000000] {
            assert!(
                frames[0]
                    .iter()
                    .any(|(_, _, pixel_color)| *pixel_color == color),
                "Rat texture should include {color:#08x}"
            );
        }
    }

    #[test]
    fn kikimora_matches_reference_texture_and_has_a_two_frame_walk_cycle() {
        let mut sprites = load_all();
        let kikimora = sprites.get_mut("kikimora").unwrap();

        assert_eq!((kikimora.w, kikimora.h), (8, 8));
        assert_eq!(kikimora.nframes, 2);

        let frames: Vec<Vec<_>> = (0..kikimora.nframes)
            .map(|frame| {
                kikimora
                    .get(frame, false, false, false)
                    .iter()
                    .map(|px| (px.x, px.y, px.c))
                    .collect()
            })
            .collect();
        assert!(frames.windows(2).all(|pair| pair[0] != pair[1]));
        for color in [0x58364e, 0x59713f, 0xb34339, 0x455529, 0x3d462e, 0x2d283c] {
            assert!(
                frames[0]
                    .iter()
                    .any(|(_, _, pixel_color)| *pixel_color == color),
                "Kikimora texture should include {color:#08x}"
            );
        }
    }

    #[test]
    fn wolf_matches_reference_size_and_has_a_walk_cycle() {
        let mut sprites = load_all();
        let wolf = sprites.get_mut("wolf").unwrap();

        assert_eq!((wolf.w, wolf.h), (8, 8));
        assert_eq!(wolf.nframes, 4);

        let frames: Vec<Vec<_>> = (0..wolf.nframes)
            .map(|frame| {
                wolf.get(frame, false, false, false)
                    .iter()
                    .map(|px| (px.x, px.y, px.c))
                    .collect()
            })
            .collect();
        assert!(frames.windows(2).all(|pair| pair[0] != pair[1]));
    }

    #[test]
    fn mountain_troll_matches_reference_texture() {
        let mut sprites = load_all();
        let troll = sprites.get_mut("troll").unwrap();

        assert_eq!((troll.w, troll.h), (8, 10));
        assert_eq!(troll.nframes, 4);

        let expected = [
            "...LL%..",
            "..L%%%L.",
            ".%ğ%IjLL",
            ".sL%Lg%L",
            ".LLIğdV.",
            "LLğd%LL.",
            "%ğbţnI..",
            "%LñQn...",
            ".%I.ğI..",
            "LL%.dII.",
        ];
        let actual: Vec<_> = troll
            .get(0, false, false, false)
            .iter()
            .map(|px| (px.x as usize, px.y as usize, px.c))
            .collect();
        let expected: Vec<_> = expected
            .iter()
            .enumerate()
            .flat_map(|(y, row)| {
                row.chars()
                    .enumerate()
                    .filter_map(move |(x, ch)| super::pal(ch).map(|color| (x, y, color)))
            })
            .collect();

        assert_eq!(actual, expected);

        let frames: Vec<Vec<_>> = (0..troll.nframes)
            .map(|frame| {
                troll
                    .get(frame, false, false, false)
                    .iter()
                    .map(|px| (px.x, px.y, px.c))
                    .collect()
            })
            .collect();
        for (index, frame) in frames.iter().enumerate() {
            assert!(!frames[..index].contains(frame));
        }
    }

    #[test]
    fn werewolf_matches_reference_frames_and_repeats_frame_one_as_three() {
        let mut sprites = load_all();
        let werewolf = sprites.get_mut("werewolf").unwrap();

        assert_eq!((werewolf.w, werewolf.h), (8, 8));
        assert_eq!(werewolf.nframes, 4);

        let frames: Vec<Vec<_>> = (0..werewolf.nframes)
            .map(|frame| {
                werewolf
                    .get(frame, false, false, false)
                    .iter()
                    .map(|px| (px.x, px.y, px.c))
                    .collect()
            })
            .collect();
        assert_eq!(frames[0], frames[2]);
        assert_ne!(frames[0], frames[1]);
        assert_ne!(frames[0], frames[3]);
        assert_ne!(frames[1], frames[3]);
        for color in [0x221e2d, 0x2d283c, 0xb34339, 0x000000, 0x3e354d] {
            assert!(
                frames[0]
                    .iter()
                    .any(|(_, _, pixel_color)| *pixel_color == color),
                "werewolf frame should include {color:#08x}"
            );
        }
    }

    #[test]
    fn draugr_matches_custom_texture_and_has_a_walk_cycle() {
        let mut sprites = load_all();
        let draugr = sprites.get_mut("draugr").unwrap();

        assert_eq!((draugr.w, draugr.h), (8, 10));
        assert_eq!(draugr.nframes, 4);

        let reference = [
            ".!!##...", "!#@$@#..", "###$$.^.", "#&###^*.", ".&((^**)", ".&(^$.i.", ".$^qq...",
            ".^qqq...", ".+..+...", ".+..+...",
        ];
        let expected: Vec<_> = reference
            .iter()
            .enumerate()
            .flat_map(|(y, row)| {
                row.chars().enumerate().filter_map(move |(x, ch)| {
                    super::pal(ch).map(|color| (x as i16, y as i16, color))
                })
            })
            .collect();
        let frames: Vec<Vec<_>> = (0..draugr.nframes)
            .map(|frame| {
                draugr
                    .get(frame, false, false, false)
                    .iter()
                    .map(|px| (px.x, px.y, px.c))
                    .collect()
            })
            .collect();

        assert_eq!(frames[0], expected);
        assert!(frames.windows(2).all(|pair| pair[0] != pair[1]));
        for color in [0x4c5536, 0x8abfe4, 0xb4a88a, 0x5d4333, 0xb34339] {
            assert!(
                frames[0]
                    .iter()
                    .any(|(_, _, pixel_color)| *pixel_color == color),
                "Draugr should include {color:#08x}"
            );
        }
    }

    #[test]
    fn boar_matches_reference_texture_and_animation() {
        let mut sprites = load_all();
        let boar = sprites.get_mut("boar").unwrap();

        assert_eq!((boar.w, boar.h), (8, 8));
        assert_eq!(boar.nframes, 3);

        let frames: Vec<Vec<_>> = (0..boar.nframes)
            .map(|frame| {
                boar.get(frame, false, false, false)
                    .iter()
                    .map(|px| (px.x, px.y, px.c))
                    .collect()
            })
            .collect();
        assert_ne!(frames[0], frames[1]);
        assert_ne!(frames[1], frames[2]);
        for color in [0x8f5547, 0x613c2f, 0x704436, UI_FG] {
            assert!(
                frames[0]
                    .iter()
                    .any(|(_, _, pixel_color)| *pixel_color == color),
                "Boar texture should include {color:#08x}"
            );
        }
        assert!(
            frames[0]
                .iter()
                .any(|&(x, y, color)| (x, y, color) == (5, 3, 0x000000)),
            "Boar texture should include its opaque black pixel"
        );
        assert_eq!(
            frames[1].iter().map(|&(_, y, _)| y).min(),
            Some(frames[0].iter().map(|&(_, y, _)| y).min().unwrap() - 1),
            "Second frame should be one pixel higher"
        );
        assert_eq!(
            frames[2].iter().map(|&(_, y, _)| y).min(),
            Some(frames[0].iter().map(|&(_, y, _)| y).min().unwrap() - 1),
            "Third frame should be one pixel higher"
        );
    }

    #[test]
    fn erymanthian_boar_matches_reference_texture_and_animation() {
        let mut sprites = load_all();
        let boar = sprites.get_mut("erymanthian_boar").unwrap();

        assert_eq!((boar.w, boar.h), (11, 9));
        assert_eq!(boar.nframes, 4);

        let frames: Vec<Vec<_>> = (0..boar.nframes)
            .map(|frame| {
                boar.get(frame, false, false, false)
                    .iter()
                    .map(|px| (px.x, px.y, px.c))
                    .collect()
            })
            .collect();
        assert_eq!(frames[0].iter().map(|&(_, y, _)| y).min(), Some(1));
        assert_eq!(frames[1].iter().map(|&(_, y, _)| y).min(), Some(1));
        assert_eq!(frames[2].iter().map(|&(_, y, _)| y).min(), Some(0));
        assert_eq!(frames[3].iter().map(|&(_, y, _)| y).min(), Some(0));
        assert_ne!(frames[0], frames[1]);
        assert_ne!(frames[2], frames[3]);
        for color in [0x8f5547, 0x704436, 0x613c2f, 0xb34339, UI_FG, 0xe7bdac] {
            assert!(
                frames[0]
                    .iter()
                    .any(|(_, _, pixel_color)| *pixel_color == color),
                "Erymanthian Boar texture should include {color:#08x}"
            );
        }
    }

    #[test]
    fn brown_bear_texture_has_a_four_frame_animation() {
        let mut sprites = load_all();
        let bear = sprites.get_mut("brown_bear").unwrap();

        assert_eq!((bear.w, bear.h), (11, 8));
        assert_eq!(bear.nframes, 4);

        let frames: Vec<Vec<_>> = (0..bear.nframes)
            .map(|frame| {
                bear.get(frame, false, false, false)
                    .iter()
                    .map(|px| (px.x, px.y, px.c))
                    .collect()
            })
            .collect();
        assert!(frames
            .iter()
            .all(|frame| frame.iter().map(|&(_, y, _)| y).min() == Some(0)));
        assert_eq!(frames[0], frames[2]);
        assert_ne!(frames[0], frames[1]);
        assert_ne!(frames[2], frames[3]);
        for color in [0x653d2d, 0x704436, 0x58364e, 0x3d443c, 0x000000] {
            assert!(
                frames[0]
                    .iter()
                    .any(|&(_, _, pixel_color)| pixel_color == color),
                "Brown Bear texture should include {color:#08x}"
            );
        }
        assert!(frames[0]
            .iter()
            .any(|&(x, y, color)| (x, y, color) == (7, 1, 0x000000)));
    }

    #[test]
    fn drake_uses_pre_scaled_art_and_keeps_its_flap_cycle() {
        let sprites = load_all();
        let drake = &sprites["drake"];

        assert_eq!((drake.w, drake.h), (12, 9));
        assert_eq!(drake.nframes, 4);
    }

    #[test]
    fn catapult_has_ready_and_fired_frames() {
        let mut sprites = load_all();
        for (name, size) in [
            ("catapult", (8, 9)),
            ("catapult_tier_2", (9, 9)),
            ("catapult_tier_3", (10, 11)),
        ] {
            let catapult = sprites.get_mut(name).unwrap();

            assert_eq!((catapult.w, catapult.h), size);
            assert_eq!(catapult.nframes, 2);
            let ready: Vec<_> = catapult
                .get(0, false, false, false)
                .iter()
                .map(|px| (px.x, px.y, px.c))
                .collect();
            let fired: Vec<_> = catapult
                .get(1, false, false, false)
                .iter()
                .map(|px| (px.x, px.y, px.c))
                .collect();
            assert_ne!(ready, fired);
        }
    }

    #[test]
    fn barracks_and_defender_sprites_are_available() {
        let mut sprites = load_all();
        let barracks = sprites.get_mut("barracks").unwrap();
        assert_eq!((barracks.w, barracks.h), (8, 10));
        assert_eq!(barracks.nframes, 1);
        let defender = sprites.get_mut("defender_tier_3").unwrap();
        assert_eq!((defender.w, defender.h), (9, 9));
        assert_eq!(defender.nframes, 1);
    }

    #[test]
    fn scenery_and_redrawn_sprites_have_no_pure_black_and_exist() {
        let mut sprites = load_all();
        for name in [
            "pine",
            "oak",
            "rock",
            "rock2",
            "rock3",
            "rock4",
            "rock5",
            "mushroom_fly_agaric",
            "mushroom_inkcaps",
            "mushroom_chanterelles",
            "mushroom_button",
            "bush",
            "chapel",
            "chapel_tier_2",
            "chapel_tier_3",
            "barracks",
            "defender_tier_1",
            "defender_tier_2",
            "defender_tier_3",
            "gate",
            "wall_h",
            "wall_v",
            "wall_tower",
        ] {
            let sp = sprites.get_mut(name).expect(name);
            let pixels = sp.get(0, false, false, false);
            assert!(!pixels.is_empty(), "{} sprite should have pixels", name);
            for px in pixels {
                assert_ne!(
                    px.c, 0x000000,
                    "{} should have no 0x000000 black pixels",
                    name
                );
                assert_ne!(
                    px.c, 0x101314,
                    "{} should have no near-black 0x101314 pixels",
                    name
                );
                assert_ne!(
                    px.c, 0x1b241f,
                    "{} should have no near-black 0x1b241f pixels",
                    name
                );
            }
        }
    }

    #[test]
    fn gate_sprite_is_available_and_matches_reference_size() {
        let mut sprites = load_all();
        let gate = sprites.get_mut("gate").unwrap();
        assert_eq!((gate.w, gate.h), (8, 10));
        assert_eq!(gate.nframes, 1);
        let castle = sprites.get_mut("castle").unwrap();
        assert_eq!((castle.w, castle.h), (8, 10));
        let wall_h = sprites.get_mut("wall_h").unwrap();
        assert_eq!((wall_h.w, wall_h.h), (8, 9));
        assert_eq!(wall_h.nframes, 1);
        let wall_v = sprites.get_mut("wall_v").unwrap();
        assert_eq!((wall_v.w, wall_v.h), (8, 8));
        assert_eq!(wall_v.nframes, 1);
        let tower = sprites.get_mut("wall_tower").unwrap();
        assert_eq!((tower.w, tower.h), (8, 14));
        assert_eq!(tower.nframes, 1);
    }

    #[test]
    fn sheep_sprites_are_well_formed_with_walk_and_graze_cycles() {
        let mut sprites = load_all();
        let sheep = sprites.get_mut("sheep").unwrap();
        assert_eq!((sheep.w, sheep.h), (8, 7));
        assert_eq!(sheep.nframes, 4);

        let frames: Vec<Vec<_>> = (0..sheep.nframes)
            .map(|frame| {
                sheep
                    .get(frame, false, false, false)
                    .iter()
                    .map(|px| (px.x, px.y, px.c))
                    .collect()
            })
            .collect();
        assert_eq!(frames[0], frames[2]);
        assert_ne!(frames[0], frames[1]);
        assert_ne!(frames[1], frames[3]);

        let graze = sprites.get_mut("sheep_graze").unwrap();
        assert_eq!((graze.w, graze.h), (8, 7));
        assert_eq!(graze.nframes, 2);
        let g0: Vec<_> = graze
            .get(0, false, false, false)
            .iter()
            .map(|px| (px.x, px.y, px.c))
            .collect();
        let g1: Vec<_> = graze
            .get(1, false, false, false)
            .iter()
            .map(|px| (px.x, px.y, px.c))
            .collect();
        assert_ne!(g0, g1);

        for px in g0.iter().chain(frames[0].iter()) {
            assert_ne!(px.2, 0x000000);
            assert_ne!(px.2, 0x101314);
            assert_ne!(px.2, 0x1b241f);
        }
    }
}
