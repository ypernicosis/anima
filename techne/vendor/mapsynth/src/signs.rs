// SPDX-License-Identifier: MPL-2.0
//! Hieroglyphs: about ninety signs with the numbers of Gardiner's list, in our own drawing, and
//! lines and columns of them set as the scribes set them.
//!
//! A text is written in the usual way of typing hieroglyphs: signs or groups follow each other
//! with `-`, `:` puts one under the other, `*` beside the other, and brackets hold a group
//! together: `M23-X1:R4-X8-Q1-D4`. `<` and `>` open and close a king's ring. The drawings look to
//! the left; a text that runs from the right has them the other way round.
//!
//! The drawing language: a letter for the pigment, then a closed path (`Y M…`), a rod along a line
//! (`Y=8 M…`) or an oval (`Y@x,y,r` or `Y@x,y,rx,ry`); `~w M…` is a groove and `/Kw M…` a painted
//! line. A hundred units are the height of a full square.
use crate::bas::{Bas, Place, earth};

type V = [f32; 3];

struct Sign {
    code: &'static str,
    size: [f32; 2],
    draw: &'static str,
}

const fn s(code: &'static str, w: f32, h: f32, draw: &'static str) -> Sign {
    Sign { code, size: [w, h], draw }
}

/// A bird's legs, feet to the left, from the middle of its body.
macro_rules! legs {
    () => {
        "S=3.6 M44 74 L39 100; S=3.6 M54 74 L51 100; S M16 100 L38 96 L43 98 L46 103 H16 Z; S M30 100 L50 96 L56 98 L59 103 H30 Z;"
    };
}

const SIGNS: &[Sign] = &[
    // people
    s(
        "A1",
        66.0,
        98.0,
        "S M20 62 C28 54 38 50 44 52 L62 66 C64 76 62 84 58 90 L60 97 H6 L8 91 L20 89 C16 82 16 70 20 62 Z; W M22 70 C32 62 48 62 62 68 C64 78 62 86 58 90 L26 90 C20 84 18 76 22 70 Z; S M26 30 C32 26 50 26 58 31 L62 48 L54 64 L36 64 L30 46 Z; S M28 30 L14 40 L4 28 L0 30 L10 48 C14 50 18 48 22 46 L34 40 Z; S M56 32 L65 50 L50 58 L38 50 L36 53 L48 64 C52 66 54 64 58 62 L66 56 Z; S M28 16 C26 6 34 1 40 2 L46 26 L34 28 C33 25 30 25 28 24 L27 20 Z; K M29 8 C32 -2 50 -2 53 9 L54 28 L43 27 L42 12 L31 9 Z; /K1.6 M30 13 L36 12; ~1.6 M24 80 C34 74 46 74 56 80",
    ),
    s(
        "A40",
        58.0,
        98.0,
        "W M16 60 C22 48 32 36 38 32 C50 32 56 44 56 60 L56 96 H4 L5 90 L18 88 C14 80 13 68 16 60 Z; ~1.8 M20 88 C26 78 32 66 32 56; S M14 14 C14 4 24 1 30 4 L32 26 L24 32 C22 27 18 27 17 25 L13 20 Z; B M18 8 C22 -3 44 -3 45 12 L46 44 L34 44 L31 16 L28 10 Z; K M17 25 L23 28 L15 42 C14 38 15 32 17 25 Z; ~1 M37 14 V42; ~1 M41 14 V42; /K1.8 M17 13 L24 13",
    ),
    s(
        "B1",
        56.0,
        98.0,
        "R M14 60 C22 48 30 36 36 32 C48 32 54 44 54 60 L54 96 H2 L3 90 L16 88 C12 80 11 68 14 60 Z; ~1.8 M18 88 C24 78 30 66 30 56; P M12 14 C12 4 22 1 28 4 L30 26 L22 32 C20 27 16 27 15 25 L11 20 Z; K M16 8 C20 -3 42 -3 43 12 L45 50 L32 50 L29 16 L26 10 Z; ~1 M35 14 V48; ~1 M39 14 V48; /K1.8 M15 13 L22 13",
    ),
    s(
        "C10",
        50.0,
        98.0,
        "R M12 66 C20 56 26 46 32 42 C44 42 50 52 50 66 L50 97 H0 L1 91 L14 89 C10 82 9 72 12 66 Z; G M22 2 C28 -2 34 2 33 8 L31 30 L26 30 C27 22 25 14 22 10 Z; ~1 M28 4 L28 28; P M12 32 C12 25 20 22 26 25 L28 40 L20 44 C18 40 15 40 14 38 L11 36 Z; K M15 27 C18 19 38 20 39 30 L41 56 L30 56 L27 34 L25 29 Z; R=2.4 M15 29 L38 31; Y=5 M2 72 L16 70; Y=2.5 M4 62 V86; /K1.6 M14 32 L20 32",
    ),
    // parts of the body
    s(
        "D2",
        60.0,
        72.0,
        "Y M8 10 C14 -2 46 -2 52 10 C62 14 62 30 52 34 C52 52 44 58 30 70 C16 58 8 52 8 34 C-2 30 -2 14 8 10 Z; K M8 14 C12 -4 48 -4 52 14 C40 8 20 8 8 14 Z; W@20,27,7,4; W@40,27,7,4; K@20,27,3; K@40,27,3; /K2 M12 20 H26; /K2 M34 20 H48; ~2 M22 50 H38; K M23 62 L30 78 L37 62 Z",
    ),
    s("D4", 92.0, 34.0, "W M0 18 C20 0 58 -4 92 14 C64 38 24 38 0 18 Z; K@45,16,13; R@45,16,7; K@45,16,4; /K2.6 M0 18 C20 0 58 -4 92 14 C64 38 24 38 0 18"),
    s(
        "D10",
        100.0,
        88.0,
        "W M8 34 C28 16 62 16 88 34 C64 50 28 50 8 34 Z; K=5 M0 20 C26 -4 74 -4 100 24; K=5 M4 35 C28 14 64 14 98 40; K=4 M8 36 C28 50 62 50 86 38; K@48,33,13; B@48,33,6; B M42 48 L52 48 L50 86 L38 66 C42 62 43 56 42 48 Z; B=5 M54 48 C62 62 72 78 86 82 C96 84 99 74 92 70 C87 68 84 73 88 76",
    ),
    s("D21", 92.0, 24.0, "R M0 12 C22 -4 70 -4 92 12 C70 28 22 28 0 12 Z; ~2 M8 12 C30 9 62 9 84 12"),
    s("D28", 70.0, 78.0, "S M10 40 L8 22 L2 14 L4 2 L8 2 L9 12 L12 1 L16 2 L15 13 L20 10 L22 14 L18 24 L20 58 H50 L52 24 L48 14 L50 10 L55 13 L54 2 L58 1 L61 12 L62 2 L66 2 L68 14 L62 22 L60 40 L61 70 C48 78 22 78 9 70 Z"),
    s("D36", 100.0, 44.0, "S M100 0 L88 0 L84 28 L30 30 C22 28 12 26 2 26 L0 29 L14 32 L4 35 L6 38 L22 38 C30 42 60 42 96 42 L100 40 Z; ~1.4 M8 30 L22 33"),
    s("D37", 100.0, 48.0, "S M100 4 L88 4 L84 32 L30 34 C22 32 12 30 2 30 L0 33 L14 36 L4 39 L6 42 L22 42 C30 46 60 46 96 46 L100 44 Z; Y M8 32 L16 0 L25 32 Z; R M13 32 L16.5 14 L20 32 Z"),
    s("D46", 98.0, 34.0, "S M98 8 L78 10 C66 2 50 2 36 4 C26 2 20 2 18 4 C20 8 26 10 32 11 L6 14 C-2 16 -2 30 6 32 L58 33 C68 32 74 28 80 26 L98 28 Z; ~1.6 M2 20 H52; ~1.6 M2 26 H50; ~1.6 M32 11 L56 12"),
    s("D54", 62.0, 60.0, "S M26 0 H42 L44 18 L50 40 L54 48 H42 L30 24 L16 48 L18 52 L0 52 L8 46 L22 18 Z; S M40 44 H56 L56 52 H36 Z"),
    s("D58", 56.0, 94.0, "S M30 0 H54 C52 24 56 50 54 74 L56 92 H2 C2 86 8 84 18 83 C28 80 34 74 34 60 C34 40 32 20 30 0 Z; ~1.4 M6 88 H20; ~1.6 M46 72 C50 76 50 80 46 82"),
    // beasts
    s(
        "E15",
        100.0,
        86.0,
        "K M18 8 L22 0 L26 10 L30 2 L32 14 C36 20 40 30 46 34 C60 32 76 34 86 42 C92 48 92 52 90 56 L96 80 L91 82 L82 58 L74 60 H50 L20 61 L6 62 L6 57 L26 54 C24 46 22 36 20 28 L6 26 L0 22 L12 16 Z; W M0 62 H86 V86 H0 Z; ~2 M0 68 H86; R M12 72 H40 V84 H12 Z; R M48 72 H76 V84 H48 Z; Y=3 M23 26 L35 22; /W2 M16 17 L20 17",
    ),
    s(
        "E17",
        100.0,
        88.0,
        "K M4 22 L0 18 L14 12 L16 0 L22 9 L26 0 L29 14 C32 22 38 30 46 34 L76 34 C88 34 94 44 95 58 L99 84 L93 84 L86 58 L84 68 L87 84 L90 88 H78 L76 70 L68 58 L50 58 L50 84 L53 88 H41 L42 62 L38 60 L36 84 L38 88 H26 L31 56 C26 44 24 34 20 26 Z; Y=3 M23 25 L33 20; /W2 M15 16 L20 16",
    ),
    s(
        "E23",
        100.0,
        58.0,
        "Y M10 14 C12 4 24 -1 32 4 C44 6 48 18 50 24 C62 20 76 20 84 28 C90 34 90 44 86 50 L66 57 H52 L56 50 L28 50 L22 57 H0 C0 52 6 50 16 48 C22 40 20 32 16 27 L7 24 L6 18 Z; Y=5 M84 46 C98 48 100 34 92 26 C86 20 78 20 78 14; T M26 6 C40 4 48 18 47 32 C46 40 38 44 30 42 C34 32 34 18 26 6 Z; ~1.4 M30 10 C38 18 39 30 35 40; ~1.8 M62 50 C64 38 72 32 82 34; /K1.8 M13 13 L18 12",
    ),
    s(
        "E34",
        96.0,
        84.0,
        "T M10 34 C12 24 24 20 32 26 C44 38 56 36 70 40 C84 44 90 54 88 66 L96 64 L92 74 L82 78 L84 84 H56 L60 78 L40 72 L30 76 L26 84 H8 L12 78 L24 70 C24 58 22 50 18 46 L8 44 L4 40 Z; T M26 28 C22 12 30 2 46 0 C46 12 40 22 32 29 Z; T M30 28 C34 14 48 6 66 8 C62 20 48 28 36 31 Z; R M33 24 C37 15 48 9 60 10 C54 19 44 24 35 28 Z; ~1.6 M58 78 C56 62 66 52 80 54; /K2 M13 34 L19 32",
    ),
    s(
        "F4",
        86.0,
        84.0,
        "Y M22 14 C26 2 44 -2 56 6 C72 12 78 30 80 48 C82 62 82 74 78 84 L4 84 C-2 82 0 74 8 74 L50 70 C54 60 50 48 42 42 L24 40 L16 34 L18 26 Z; T M46 4 C66 4 78 26 74 54 C70 62 60 64 54 60 C60 44 58 20 46 4 Z; ~1.6 M54 10 C66 24 68 42 62 58; /K2 M27 18 L34 16; ~1.6 M6 79 H18",
    ),
    s("F12", 46.0, 98.0, "T M8 4 L14 0 L18 9 L23 0 L28 11 C32 16 32 22 29 26 L31 88 L36 96 H14 L20 88 L18 32 L4 27 L0 21 L10 13 Z; ~1.6 M20 40 H30; ~1.6 M20 47 H30; /K2 M12 16 L17 15"),
    s("F31", 40.0, 98.0, "R=7 M10 4 C8 30 14 50 24 66 L36 94; R=6 M30 4 C28 24 24 48 20 66 L6 94; Y=5 M6 34 H34; T=5 M20 4 L21 60"),
    s("F35", 30.0, 98.0, "Y=4 M15 0 V60; Y=4 M4 14 H26; R M15 58 C28 60 30 74 28 82 C26 92 20 97 15 97 C10 97 4 92 2 82 C0 74 2 60 15 58 Z; Y M15 68 C21 70 23 78 21 84 C19 90 11 90 9 84 C7 78 9 70 15 68 Z"),
    // birds
    s(
        "G1",
        88.0,
        104.0,
        concat!(
            legs!(),
            "Y M12 10 C16 1 30 -1 37 6 C42 12 44 22 54 32 C68 46 80 66 88 88 L80 92 L70 84 C64 82 58 80 54 78 C44 82 30 78 23 66 C14 52 16 38 20 28 C19 24 17 21 14 19 L1 18 C-1 16 1 13 4 12 Z; W M22 32 C30 28 42 30 50 38 C62 52 74 68 82 86 L68 78 C50 74 34 62 26 50 C22 44 20 38 22 32 Z; K M66 60 L88 88 L80 92 L70 84 L60 74 Z; ~1.4 M32 40 C44 52 58 64 70 72; ~1.4 M28 48 C40 60 54 70 66 76; /K2.2 M20 9 L26 9"
        ),
    ),
    s(
        "G5",
        90.0,
        104.0,
        concat!(
            legs!(),
            "W M14 10 C18 0 34 -2 40 8 C44 18 50 26 58 36 C70 50 82 66 90 84 L80 90 L70 82 C64 82 58 80 54 78 C42 82 28 76 21 64 C12 48 14 36 18 27 C16 25 13 24 10 23 C8 25 7 27 5 29 C1 24 2 14 14 10 Z; B M26 30 C36 26 48 30 56 40 C68 54 78 68 86 84 L70 78 C52 72 38 62 30 52 C24 44 22 36 26 30 Z; B M14 10 C18 0 34 -2 40 8 C42 14 44 18 47 23 C36 24 30 20 28 13 Z; K M20 14 L27 14 L25 26 C22 24 20 20 20 14 Z; ~1.4 M36 38 C48 52 62 64 74 72; ~1.4 M31 45 C42 58 54 68 68 74; /R1.6 M22 34 C18 44 20 56 28 66; W@22,11,3; K@22,11,1.6"
        ),
    ),
    s(
        "G14",
        92.0,
        104.0,
        concat!(
            legs!(),
            "Y M10 10 C14 1 26 0 32 8 C33 18 26 26 32 34 C44 32 60 42 70 56 C80 68 88 78 92 90 L82 92 L72 84 C64 82 58 80 54 78 C42 82 28 78 22 64 C17 52 22 44 22 36 C16 28 22 22 20 18 L10 20 C6 24 5 25 3 24 C1 18 4 13 10 10 Z; G M30 36 C44 34 58 44 68 57 C78 70 86 80 90 90 L74 80 C54 74 38 64 32 54 C28 48 26 42 30 36 Z; ~1.4 M40 44 C52 56 66 68 78 78; ~1.4 M36 52 C48 64 60 72 72 78; /K2 M17 9 L23 9"
        ),
    ),
    s(
        "G17",
        88.0,
        104.0,
        concat!(
            legs!(),
            "Y M6 4 C10 0 14 3 20 3 C26 3 32 -1 38 3 C44 10 42 20 46 28 C62 42 78 66 88 90 L80 94 L70 86 C62 84 56 80 52 78 C40 82 26 78 18 64 C8 48 8 32 9 24 C4 18 3 10 6 4 Z; T M28 32 C40 30 50 36 58 48 C70 62 78 76 84 90 L68 80 C50 76 36 64 30 54 C25 46 24 38 28 32 Z; W@15,12,7; W@29,12,7; K@15,12,3.4; K@29,12,3.4; K M20 15 H24 L22 22 Z; ~1.4 M36 40 C48 54 60 68 72 78; ~1.4 M31 47 C42 62 54 72 66 78; /N2 M18 32 V44; /N2 M22 48 V58; /N2 M14 40 V50; ~1.4 M10 26 C20 31 34 31 44 25"
        ),
    ),
    s(
        "G25",
        96.0,
        104.0,
        concat!(
            legs!(),
            "G M20 10 C22 0 34 -2 40 8 C46 12 50 22 48 28 C64 34 76 48 88 66 L96 72 L78 76 C68 82 50 84 38 76 C24 66 18 48 28 34 C32 28 30 22 26 20 C14 22 8 30 5 42 C0 34 8 14 20 10 Z; K M40 8 C48 10 52 22 48 30 C44 26 40 18 40 8 Z; K M76 56 L96 72 L78 76 L68 72 Z; ~1.6 M36 44 C48 58 62 66 80 70; ~1.4 M32 52 C44 66 58 72 72 74; /W2 M26 10 L31 10"
        ),
    ),
    s(
        "G39",
        98.0,
        104.0,
        concat!(
            legs!(),
            "E M10 8 C14 -1 28 0 30 10 C32 22 28 30 32 36 C48 34 66 46 78 60 L98 70 L82 74 C72 80 50 84 38 78 C20 70 16 50 20 34 C22 26 20 22 18 19 L2 20 C-1 17 1 14 5 13 Z; B M36 40 C52 40 66 50 76 62 L64 68 C48 66 36 56 36 40 Z; ~1.4 M42 46 C52 56 62 60 72 63; ~1.4 M39 52 C48 62 56 66 66 67; /K2.2 M16 9 L22 9; /R1.8 M4 16.5 L17 15.5"
        ),
    ),
    s(
        "G43",
        70.0,
        104.0,
        concat!(
            legs!(),
            "Y M10 14 C12 2 28 0 34 10 C38 18 38 24 44 30 C56 40 64 52 70 62 L60 64 C62 74 54 80 46 80 C32 82 18 70 16 54 C14 42 18 34 18 28 C14 26 12 24 10 21 L1 23 C0 19 5 16 10 14 Z; T M34 34 C44 38 50 48 48 58 L42 62 C34 60 28 48 30 38 Z; ~1.4 M36 40 L43 56; /N2 M22 44 V52; /N2 M24 58 V65; /N2 M52 56 V64; /K2.2 M18 11 L24 11"
        ),
    ),
    // feathers, snakes, insects
    s("H6", 34.0, 100.0, "G M6 100 V12 C4 -2 32 -4 32 10 C32 16 27 19 22 18 C28 30 32 46 33 62 C26 68 18 72 12 80 V100 Z; Y=4 M7 100 V12; ~1.2 M12 30 L24 34; ~1.2 M12 42 L28 46; ~1.2 M12 54 L30 57; ~1.2 M12 66 L22 66"),
    s("I9", 100.0, 34.0, "Y M4 14 C8 8 18 8 22 14 C34 26 46 26 58 20 C70 14 86 20 100 24 C84 27 72 26 62 29 C46 35 28 34 16 24 L6 22 C2 20 2 16 4 14 Z; Y=3 M12 11 L4 1; Y=3 M16 10 L18 0; /K2 M9 14.5 H12; /N1.6 M28 24 C40 32 52 28 64 23"),
    s("I10", 82.0, 88.0, "Y M2 4 C8 -2 18 0 22 6 C26 16 20 24 28 28 C42 32 62 24 70 36 C78 50 72 70 82 86 L76 88 C66 74 70 54 62 42 C50 36 34 44 20 36 C10 30 14 18 10 13 L2 11 Z; /K2 M8 5 L12 5; /N1.6 M26 32 C42 36 58 30 65 40 C72 54 70 70 78 84"),
    s(
        "I12",
        62.0,
        92.0,
        "Y M12 14 C12 4 24 2 28 8 C40 14 40 34 34 48 C32 58 40 62 50 60 C58 58 62 66 56 72 C62 78 58 86 50 86 H12 C6 86 6 80 12 80 L42 79 C46 76 44 72 40 72 C22 74 16 62 20 48 C14 36 12 26 16 20 L8 18 Z; B M20 16 C32 18 32 36 27 46 C20 38 17 26 20 16 Z; R=2 M22 24 H31; R=2 M22 32 H31; /K2 M17 10 L21 10",
    ),
    s(
        "L1",
        66.0,
        96.0,
        "K=4 M24 26 L10 18 L12 4; K=4 M42 26 L56 18 L54 4; K=4 M18 50 L4 46 L2 34; K=4 M48 50 L62 46 L64 34; K=4 M20 70 L6 78 L8 94; K=4 M46 70 L60 78 L58 94; B M18 40 C10 60 16 84 33 92 C50 84 56 60 48 40 Z; B M16 26 C22 18 44 18 50 26 L49 40 H17 Z; B M22 20 C22 12 28 8 33 8 C38 8 44 12 44 20 Z; ~2 M33 41 V90; ~1.2 M24 44 C20 60 24 76 31 86; ~1.2 M42 44 C46 60 42 76 35 86; ~1.6 M16 40 H50",
    ),
    s(
        "L2",
        92.0,
        94.0,
        "K=3 M36 68 L24 78 L26 92; K=3 M42 72 L36 82 L40 92; K=3 M50 72 L50 82 L54 92; K=3 M12 44 L0 26; K=3 M14 44 L10 24; G M32 46 C30 26 38 8 50 0 C56 16 50 36 40 50 Z; G M42 50 C48 34 66 18 92 12 C86 32 66 50 48 56 Z; ~1.4 M36 46 L48 10; ~1.4 M46 52 L82 20; Y M4 58 C4 46 16 40 24 46 C36 42 48 48 50 58 C64 56 82 66 88 86 C74 90 56 82 50 70 C40 76 28 74 22 66 C16 70 6 68 4 58 Z; R=3 M58 62 L55 76; R=3 M66 65 L63 82; R=3 M74 71 L72 86; K@12,55,3",
    ),
    // plants
    s("M12", 38.0, 98.0, "G=4 M18 90 V24; G M2 14 C6 0 28 -2 36 8 C30 8 26 12 30 18 C24 26 8 26 2 14 Z; G M2 90 C6 80 30 80 36 90 L38 97 H0 Z; ~1.4 M18 82 V96; G=3 M18 80 L6 70; G=3 M18 80 L30 70"),
    s("M17", 26.0, 98.0, "G M12 98 V66 L0 62 C2 40 6 16 12 2 C18 4 24 8 24 14 V98 Z; ~1.6 M12 64 C14 44 14 24 13 10; ~1.2 M6 56 L12 48; ~1.2 M7 44 L13 36; ~1.2 M9 32 L13 25"),
    s("M18", 48.0, 98.0, "G M18 74 V56 L6 52 C8 34 12 14 18 2 C24 4 30 8 30 14 V74 Z; ~1.6 M18 54 C20 38 20 20 19 10; S M16 70 H32 L34 78 L44 88 L46 96 H32 L24 82 L12 90 L12 96 H0 L4 88 L16 80 Z"),
    s("M23", 54.0, 98.0, "G=5 M26 96 V12 C26 0 10 0 9 12 V18; G=4.4 M26 62 C18 50 6 50 2 62; G=4.4 M26 62 C34 50 46 50 51 62; G=4.4 M26 74 C18 62 8 64 5 76; G=4.4 M26 74 C34 62 44 64 48 76; Y=6 M18 95 H34"),
    // sky, earth, water
    s("N1", 100.0, 24.0, "B M0 0 H100 V24 C98 16 94 12 88 12 H12 C6 12 2 16 0 24 Z; Y@15,6,1.6; Y@32,6,1.6; Y@50,6,1.6; Y@68,6,1.6; Y@85,6,1.6"),
    s("N5", 50.0, 50.0, "R@25,25,24; ~2 M25 18 C34 18 34 32 25 32 C16 32 16 18 25 18"),
    s("N14", 86.0, 84.0, "Y M43 0 L49 32 L86 30 L54 45 L70 84 L43 54 L16 84 L32 45 L0 30 L37 32 Z; R@43,42,6"),
    s("N16", 100.0, 28.0, "T M6 0 H94 C102 4 102 10 94 14 H6 C-2 10 -2 4 6 0 Z; R@28,23,4; R@50,23,4; R@72,23,4; /N1.4 M8 7 H92"),
    s("N25", 100.0, 46.0, "T M0 46 V8 C2 -2 10 -2 14 8 C20 24 30 24 36 10 C42 -2 58 -2 64 10 C70 24 80 24 86 8 C90 -2 98 -2 100 8 V46 Z; G M0 38 H100 V46 H0 Z; /R1.8 M4 16 L14 30; /R1.8 M42 14 L58 32; /R1.8 M88 14 L96 28"),
    s("N26", 92.0, 46.0, "T M0 46 V8 C2 -2 12 -2 18 6 C32 26 60 26 74 6 C80 -2 90 -2 92 8 V46 Z; G M0 38 H92 V46 H0 Z; /R1.8 M6 14 L18 30; /R1.8 M76 16 L86 30"),
    s("N28", 100.0, 56.0, "B M0 28 C26 -8 74 -8 100 28 L82 44 C64 26 36 26 18 44 Z; Y M12 56 C24 28 76 28 88 56 Z; ~2 M8 34 C30 4 70 4 92 34; ~2 M14 39 C34 14 66 14 86 39; /G3 M10 36 C32 8 68 8 90 36"),
    s("N29", 48.0, 48.0, "T M0 48 V44 C18 42 26 24 32 8 C36 -3 48 -2 48 10 V48 Z; /R1.6 M36 14 L42 40"),
    s("N35", 100.0, 16.0, "B=6 M2 11 L10 4 L18 11 L26 4 L34 11 L42 4 L50 11 L58 4 L66 11 L74 4 L82 11 L90 4 L98 11"),
    s("N36", 100.0, 20.0, "B M2 0 H98 V20 H2 Z; W=2 M10 7 L18 13 L26 7 L34 13 L42 7 L50 13 L58 7 L66 13 L74 7 L82 13 L90 7"),
    // buildings and furniture
    s("O1", 100.0, 54.0, "B=8 M36 50 H4 V4 H96 V50 H64"),
    s("O4", 84.0, 80.0, "B=8 M4 80 V4 H80 V72 H46 V34"),
    s("O24", 70.0, 96.0, "W M8 84 L35 2 L62 84 Z; R M0 84 H70 V96 H0 Z; Y M30.5 16 L35 2 L39.5 16 Z; /R1.4 M16 62 H54; /R1.4 M23 40 H47"),
    s("O28", 34.0, 98.0, "W M4 98 L8 20 H26 L30 98 Z; W M6 20 L4 10 H30 L28 20 Z; R=4 M17 12 V0; ~1.4 M8 30 H26; ~1.4 M8 36 H26"),
    s("O29", 100.0, 24.0, "W M0 2 L70 5 V19 L0 22 Z; W M70 3 L84 0 V24 L70 21 Z; R=4 M84 12 H100; ~1.6 M62 5 V19; ~1.6 M56 5 V19"),
    s("O34", 92.0, 14.0, "Y M0 3 H92 V11 H0 Z; R M34 0 H42 V14 H34 Z; R M50 0 H58 V14 H50 Z"),
    s("O49", 56.0, 56.0, "B@28,28,27; W=7 M8 8 L48 48; W=7 M48 8 L8 48; ~2 M28 3 C62 3 62 53 28 53 C-6 53 -6 3 28 3"),
    s("P1", 100.0, 46.0, "G M0 16 C10 26 24 30 50 30 C76 30 90 24 98 4 L100 6 C98 28 88 44 70 45 H30 C14 44 4 32 0 16 Z; Y M38 8 H64 V30 H38 Z; ~1.6 M44 10 V29; ~1.6 M51 10 V29; ~1.6 M58 10 V29; T=3 M76 28 L90 46; ~1.4 M10 28 C30 38 70 38 90 26"),
    s("Q1", 52.0, 92.0, "Y M34 0 H52 V92 H0 V48 H34 Z; B M8 56 H44 V84 H8 Z; Y M16 63 H36 V77 H16 Z; ~1.6 M34 50 H52"),
    s("Q3", 38.0, 38.0, "G M0 0 H38 V38 H0 Z; ~1.8 M0 9 H38; ~1.8 M0 19 H38; ~1.8 M0 29 H38; ~1.4 M12 0 V38; ~1.4 M26 0 V38"),
    // holy things
    s("R4", 100.0, 42.0, "G M0 28 H100 V42 H0 Z; Y M36 28 C38 18 42 12 50 0 C58 12 62 18 64 28 Z; ~1.6 M0 35 H100; ~1.6 M40 18 H60; ~1.2 M12 28 V42; ~1.2 M28 28 V42; ~1.2 M72 28 V42; ~1.2 M88 28 V42"),
    s("R8", 46.0, 100.0, "Y M38 0 H46 V100 H38 Z; G M38 4 L4 1 C0 8 0 18 3 24 L38 22 Z; ~1.4 M42 26 V98; ~1.4 M10 12 H36; ~1.6 M38 32 H46; ~1.6 M38 44 H46; ~1.6 M38 56 H46"),
    s(
        "R11",
        48.0,
        100.0,
        "Y M16 40 H32 C31 62 36 82 42 100 H6 C12 82 17 62 16 40 Z; G M4 8 C10 13 38 13 44 8 V2 H4 Z; B M4 19 C10 24 38 24 44 19 V13 H4 Z; G M4 30 C10 35 38 35 44 30 V24 H4 Z; B M4 41 C10 46 38 46 44 41 V35 H4 Z; R=2 M15 48 H33; R=2 M15 54 H33; ~1.6 M9 92 H39",
    ),
    s("S29", 30.0, 100.0, "W=8 M5 100 V14 C5 0 25 0 25 14 V68; ~1.2 M5 98 V14; /R1.6 M1 90 H9; /R1.6 M1 85 H9"),
    s("S34", 50.0, 100.0, "B=8 M25 48 C12 34 6 22 9 12 C12 2 38 2 41 12 C44 22 38 34 25 48; B M21 52 H29 L33 100 H17 Z; B M21 46 L0 43 V57 L21 54 Z; B M29 46 L50 43 V57 L29 54 Z; R M20 45 H30 V55 H20 Z"),
    s("S38", 38.0, 100.0, "Y=6 M22 100 V34 C22 24 34 22 34 12 C34 0 12 0 10 12 L6 20; B=6.4 M22 90 V80; B=6.4 M22 70 V60; B=6.4 M22 50 V42"),
    s("S40", 34.0, 100.0, "Y=5 M18 92 V26; Y M4 14 C6 6 12 4 16 5 L24 0 L23 8 C24 14 22 20 21 28 H15 C15 22 14 20 10 19 L2 21 Z; Y=4 M18 90 L10 100; Y=4 M18 90 L26 100; /K1.6 M12 10 L15 10"),
    s("S42", 26.0, 100.0, "Y M4 0 H22 C20 16 18 28 19 38 H7 C8 28 6 16 4 0 Z; G M2 38 C6 48 20 48 24 38 L26 44 C20 52 18 54 16 60 H10 C8 54 6 52 0 44 Z; Y=6 M13 58 V100; ~1.4 M10 2 L11 36; ~1.4 M16 2 L15 36"),
    s("T22", 30.0, 98.0, "R M9 0 H21 L18 56 H12 Z; B M15 98 L4 74 L0 54 L12 62 H18 L30 54 L26 74 Z; ~1.4 M15 62 V94"),
    // tools
    s("U1", 92.0, 92.0, "G M56 0 H72 L70 24 L90 30 C94 34 88 40 86 44 C72 68 44 86 4 92 C0 90 0 86 4 84 C36 72 56 54 66 36 L54 30 Z; ~1.6 M12 86 C42 76 62 58 74 38"),
    s("U6", 60.0, 84.0, "T=7 M10 82 C20 50 30 20 38 4; T=6 M38 4 C50 20 56 40 58 60; R=3 M22 46 L55 42"),
    s("U23", 26.0, 98.0, "T M8 0 H18 L17 44 H9 Z; B M4 44 H22 C24 62 20 82 13 98 C6 82 2 62 4 44 Z; ~1.4 M13 46 V92"),
    s("U28", 26.0, 98.0, "T=6 M13 0 V80; W M4 14 C10 8 16 8 22 14 V24 C16 30 10 30 4 24 Z; B M3 78 H23 L26 98 H0 Z; ~1.4 M4 86 H22"),
    s("U33", 28.0, 98.0, "R M10 0 H18 L18 70 H10 Z; R M6 70 H22 C26 80 26 90 20 98 H8 C2 90 2 80 6 70 Z"),
    // ropes, baskets, pots, loaves
    s("V6", 60.0, 60.0, "W M12 18 L4 0 H14 L20 14 H40 L46 0 H56 L48 18 C64 34 60 60 30 60 C0 60 -4 34 12 18 Z; R=3 M14 19 H46"),
    s("V13", 100.0, 26.0, "G=5 M2 20 C12 20 18 14 26 12 H74 C82 14 88 20 98 20; G=5 M26 12 C34 -2 44 -2 48 12; G=5 M52 12 C56 -2 66 -2 74 12"),
    s("V28", 32.0, 96.0, "W=6 M4 94 C10 82 24 74 26 64 C28 54 6 54 6 44 C6 34 26 34 26 24 C26 14 20 4 16 3; W=6 M28 94 C22 82 8 74 6 64 C4 54 26 54 26 44 C26 34 6 34 6 24 C6 14 12 4 16 3"),
    s("V30", 92.0, 30.0, "Y M0 0 H92 C88 22 70 30 46 30 C22 30 4 22 0 0 Z; ~1.6 M4 7 H88; ~1.4 M16 8 L24 26; ~1.4 M31 8 L37 29; ~1.4 M46 8 V30; ~1.4 M61 8 L55 29; ~1.4 M76 8 L68 26; /B3 M2 3 H90"),
    s("V31", 98.0, 34.0, "Y M0 0 H88 C84 22 68 30 44 30 C20 30 4 22 0 0 Z; Y=4 M86 3 C98 0 98 18 92 24; ~1.6 M4 7 H84; ~1.4 M16 8 L24 26; ~1.4 M30 8 L36 29; ~1.4 M44 8 V30; ~1.4 M58 8 L52 29; ~1.4 M72 8 L64 26; /G3 M2 3 H86"),
    s("W14", 32.0, 98.0, "W M8 4 H24 L22 20 C32 26 32 38 28 48 L22 92 H10 L4 48 C0 38 0 26 10 20 Z; B M6 0 H26 V6 H6 Z; B=3 M3 34 H29; ~1.4 M10 20 H22"),
    s("W19", 52.0, 84.0, "R M14 0 H30 L28 12 C42 18 44 40 36 60 C32 74 28 82 22 84 C16 82 12 74 8 60 C0 40 2 18 16 12 Z; W=4 M8 60 C20 50 40 48 50 56; T=3 M4 30 C-2 20 4 8 14 10"),
    s("W24", 42.0, 40.0, "B M11 0 H31 L29 7 C44 12 46 40 21 40 C-4 40 -2 12 13 7 Z; ~1.6 M13 7 H29"),
    s("X1", 44.0, 24.0, "Y M0 24 C2 -8 42 -8 44 24 Z; ~1.4 M4 20 H40"),
    s("X8", 40.0, 96.0, "Y M20 0 L40 96 H0 Z; R M20 48 L28 96 H12 Z"),
    s("Y1", 100.0, 34.0, "G M0 4 H100 V28 H0 Z; Y=3 M50 16 L42 6; Y=3 M50 16 L42 26; R=4 M50 2 V30; ~1.4 M0 16 H46; ~1.4 M54 16 H100"),
    s(
        "Y5",
        100.0,
        38.0,
        "G M0 12 H100 V38 H0 Z; Y M5 2 C8 -1 12 -1 14 2 V12 H5 Z; Y M19 2 C22 -1 26 -1 28 2 V12 H19 Z; Y M33 2 C36 -1 40 -1 42 2 V12 H33 Z; Y M47 2 C50 -1 54 -1 56 2 V12 H47 Z; Y M61 2 C64 -1 68 -1 70 2 V12 H61 Z; Y M75 2 C78 -1 82 -1 84 2 V12 H75 Z; Y M88 2 C90 -1 94 -1 96 2 V12 H88 Z; ~1.6 M0 20 H100; ~1.6 M0 29 H100",
    ),
    s("Z1", 10.0, 34.0, "R M1 0 H9 V34 H1 Z"),
    s("Z2", 62.0, 30.0, "R M2 0 H10 V30 H2 Z; R M27 0 H35 V30 H27 Z; R M52 0 H60 V30 H52 Z"),
    s("Z4", 30.0, 30.0, "R=6 M2 22 L10 8; R=6 M18 22 L26 8"),
    s("Aa1", 50.0, 50.0, "G@25,25,24; ~2.4 M4 14 H46; ~2.4 M1 25 H49; ~2.4 M4 36 H46"),
];

/// The pigment a letter stands for.
pub fn paint(c: char) -> V {
    match c {
        'K' => earth::BLACK,
        'W' => earth::WHITE,
        'R' => earth::RED,
        'S' => earth::BODY,
        'P' => earth::PALE,
        'Y' => earth::YELLOW,
        'B' => earth::BLUE,
        'C' => earth::SKY,
        'G' => earth::GREEN,
        'L' => earth::LEAF,
        'E' => earth::GREY,
        'T' => earth::TAN,
        'N' => earth::BROWN,
        'O' => earth::ROSE,
        'D' => earth::GOLD,
        'J' => earth::GLOW,
        _ => panic!("no such pigment: {c}"),
    }
}

/// Lays a drawing in the language of this module on the wall.
pub fn draw(b: &mut Bas, what: &str) {
    for item in what.split(';').map(str::trim).filter(|i| !i.is_empty()) {
        let first = item.chars().next().unwrap_or(' ');
        let rest = &item[1..];
        let split = |s: &str| {
            let (w, d) = s.split_once('M').unwrap_or_else(|| panic!("no path in {item}"));
            (w.trim().parse::<f32>().unwrap_or_else(|_| panic!("no width in {item}")), format!("M{d}"))
        };
        match first {
            '!' => {
                let (r, d) = rest.split_once(',').unwrap_or_else(|| panic!("no comma in {item}"));
                b.rise = r.trim().parse::<f32>().unwrap_or_else(|_| panic!("no height in {item}")) * 0.001;
                b.round = d.trim().parse::<f32>().unwrap_or_else(|_| panic!("no width in {item}")) * b.place().scale;
            }
            '~' => {
                let (w, d) = split(rest);
                b.groove(&d, w, 0.0011);
            }
            '/' => {
                let (w, d) = split(&rest[1..]);
                b.line(&d, w, paint(rest.chars().next().unwrap_or(' ')));
            }
            _ => match rest.chars().next() {
                Some('=') => {
                    let (w, d) = split(&rest[1..]);
                    b.rod(&d, w, paint(first));
                }
                Some('@') => {
                    let n: Vec<f32> = rest[1..].split(',').map(|n| n.trim().parse().unwrap_or_else(|_| panic!("not a number in {item}"))).collect();
                    let r = [n[2], *n.get(3).unwrap_or(&n[2])];
                    let ring: Vec<[f32; 2]> = (0..40).map(|i| (i as f32 / 40.0 * std::f32::consts::TAU).sin_cos()).map(|(s, c)| [n[0] + r[0] * c, n[1] + r[1] * s]).collect();
                    b.shape(&ring, paint(first));
                }
                _ => b.body(rest, paint(first)),
            },
        }
    }
}

/// The signs there are.
pub fn codes() -> impl Iterator<Item = &'static str> {
    SIGNS.iter().map(|s| s.code)
}

fn find(code: &str) -> &'static Sign {
    SIGNS.iter().find(|s| s.code == code).unwrap_or_else(|| panic!("no such sign: {code}"))
}

/// Width and height of a sign in units.
pub fn size(code: &str) -> [f32; 2] {
    find(code).size
}

/// Which way the signs look. Texts are read towards their faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// To the left: the text runs from left to right.
    Left,
    /// To the right: the text runs from right to left, the usual way.
    Right,
}

/// Carves one sign with its upper left corner at `at`, `scale` metres to the unit.
pub fn sign(b: &mut Bas, code: &str, at: [f32; 2], scale: f32, look: Look) {
    let s = find(code);
    let old = (b.rise, b.round);
    (b.rise, b.round) = ((0.026 * scale * 100.0).min(0.004), 9.0 * scale);
    b.figure();
    b.at(Place { at, scale, flip: if look == Look::Right { s.size[0] } else { 0.0 } }, |b| draw(b, s.draw));
    (b.rise, b.round) = old;
}

/// A group as it stands in its square: signs with their places.
#[derive(Debug, Clone)]
struct Block {
    size: [f32; 2],
    signs: Vec<(&'static str, [f32; 2], f32)>,
}

const GAP: f32 = 9.0;

impl Block {
    fn one(code: &str) -> Self {
        let s = find(code);
        Self { size: s.size, signs: vec![(s.code, [0.0; 2], 1.0)] }
    }
    fn scaled(mut self, k: f32) -> Self {
        self.size = self.size.map(|c| c * k);
        for s in &mut self.signs {
            s.1 = s.1.map(|c| c * k);
            s.2 *= k;
        }
        self
    }
    /// Puts blocks beside (`axis` 0) or under (1) each other, in the middle of the other direction.
    fn join(parts: Vec<Self>, axis: usize) -> Self {
        let wide = parts.iter().map(|p| p.size[1 - axis]).fold(0.0, f32::max);
        let (mut at, mut signs) = (0.0, Vec::new());
        for (n, p) in parts.into_iter().enumerate() {
            at += if n > 0 { GAP } else { 0.0 };
            let mut by = [0.0; 2];
            by[axis] = at;
            by[1 - axis] = (wide - p.size[1 - axis]) * 0.5;
            at += p.size[axis];
            signs.extend(p.signs.into_iter().map(|(c, o, k)| (c, [o[0] + by[0], o[1] + by[1]], k)));
        }
        let mut size = [wide; 2];
        size[axis] = at;
        Self { size, signs }
    }
    /// Shrinks to fit a box.
    fn fit(self, most: [f32; 2]) -> Self {
        let k = (most[0] / self.size[0]).min(most[1] / self.size[1]).min(1.0);
        self.scaled(k)
    }
}

/// Reads one group: `:` binds looser than `*`, brackets first.
fn group(text: &str) -> Block {
    let cut = |text: &str, by: char| {
        let (mut deep, mut from, mut out) = (0, 0, Vec::new());
        for (i, c) in text.char_indices() {
            match c {
                '(' => deep += 1,
                ')' => deep -= 1,
                c if c == by && deep == 0 => {
                    out.push(text[from..i].to_string());
                    from = i + 1;
                }
                _ => (),
            }
        }
        out.push(text[from..].to_string());
        out
    };
    let rows = cut(text, ':');
    if rows.len() > 1 {
        return Block::join(rows.iter().map(|r| group(r).fit([100.0, 100.0])).collect(), 1).fit([100.0, 100.0]);
    }
    let cells = cut(text, '*');
    if cells.len() > 1 {
        return Block::join(cells.iter().map(|c| group(c)).collect(), 0).fit([100.0, 100.0]);
    }
    match text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        Some(inner) => group(inner),
        None => Block::one(text.trim()),
    }
}

/// A line or column of a text ready to be cut.
#[derive(Debug, Clone)]
pub struct Text {
    blocks: Vec<(Block, bool)>,
}

/// Which way a text runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Run {
    /// In a line.
    Across,
    /// In a column.
    Down,
}

impl Text {
    /// Reads a text. Groups that stand between `<` and `>` get a ring.
    pub fn new(text: &str) -> Self {
        let mut ring = false;
        let mut blocks = Vec::new();
        for word in text.split(['-', ' ', '\n']).filter(|w| !w.is_empty()) {
            match word {
                "<" => ring = true,
                ">" => ring = false,
                w => blocks.push((group(w).fit([100.0, 100.0]), ring)),
            }
        }
        Self { blocks }
    }

    /// Its length in units when it runs that way.
    pub fn long(&self, run: Run) -> f32 {
        let axis = (run == Run::Down) as usize;
        let mut long = 0.0;
        let mut before = false;
        for (b, ring) in &self.blocks {
            if *ring != before {
                long += 16.0;
            }
            before = *ring;
            long += b.size[axis] + GAP;
        }
        long - GAP + if before { 16.0 } else { 0.0 }
    }

    /// Cuts it. `at` is the corner where the text begins: upper left, or upper right when it looks
    /// right. `scale` metres to the unit; the text is 100 units wide.
    pub fn cut(&self, b: &mut Bas, at: [f32; 2], scale: f32, run: Run, look: Look) {
        let axis = (run == Run::Down) as usize;
        let side = if look == Look::Right { -1.0 } else { 1.0 };
        let mut run_at = 0.0;
        let mut rings: Vec<[f32; 2]> = Vec::new();
        let mut before = false;
        for (block, ring) in &self.blocks {
            if *ring != before {
                if *ring {
                    rings.push([run_at + 4.0, 0.0]);
                } else if let Some(r) = rings.last_mut() {
                    r[1] = run_at - GAP + 12.0;
                }
                run_at += 16.0;
                before = *ring;
            }
            let k = if *ring { 0.80 } else { 1.0 };
            let mut from = [0.0; 2];
            from[axis] = run_at;
            from[1 - axis] = (100.0 - block.size[1 - axis] * k) * 0.5;
            from[axis] += block.size[axis] * (1.0 - k) * 0.5;
            for (code, o, s) in &block.signs {
                let w = size(code)[0] * s * k;
                let x = from[0] + o[0] * k;
                let left = if side > 0.0 { x } else { -x - w };
                sign(b, code, [at[0] + left * scale, at[1] + (from[1] + o[1] * k) * scale], scale * s * k, look);
            }
            run_at += block.size[axis] + GAP;
        }
        if before && let Some(r) = rings.last_mut() {
            r[1] = run_at - GAP + 12.0;
        }
        for [a, z] in rings {
            ring(b, at, scale, run, side, a, z);
        }
    }
}

/// A king's ring: a double rope, tied at the end.
fn ring(b: &mut Bas, at: [f32; 2], scale: f32, run: Run, side: f32, a: f32, z: f32) {
    let r = 26.0;
    let mut pts = Vec::new();
    for (c, from) in [([a + r, r], 180.0), ([z - r, r], 270.0), ([z - r, 100.0 - r], 0.0), ([a + r, 100.0 - r], 90.0)] {
        for n in 0..=12 {
            let t = (from + n as f32 * 7.5f32).to_radians();
            pts.push([c[0] + r * t.cos(), c[1] + r * t.sin()]);
        }
    }
    pts.push(pts[0]);
    let to = |p: [f32; 2]| match run {
        Run::Across => [at[0] + side * p[0] * scale, at[1] + p[1] * scale],
        Run::Down => [at[0] + side * p[1] * scale, at[1] + p[0] * scale],
    };
    let old = (b.rise, b.round);
    (b.rise, b.round) = (0.0024, 2.4 * scale);
    b.figure();
    let pts: Vec<_> = pts.into_iter().map(to).collect();
    b.band(&pts, 5.0 * scale, earth::YELLOW);
    b.band(&[to([z + 3.0, 14.0]), to([z + 3.0, 86.0])], 6.0 * scale, earth::YELLOW);
    // the rope is laid
    for w in pts.windows(2) {
        let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
        let l = d[0].hypot(d[1]).max(1e-6);
        let n = (l / (4.0 * scale)).ceil() as usize;
        for i in 0..n {
            let t = i as f32 / n as f32;
            let (c, u) = ([w[0][0] + d[0] * t, w[0][1] + d[1] * t], [d[0] / l * scale, d[1] / l * scale]);
            b.score(&[[c[0] - u[0] * 1.2 - u[1] * 2.5, c[1] - u[1] * 1.2 + u[0] * 2.5], [c[0] + u[0] * 1.2 + u[1] * 2.5, c[1] + u[1] * 1.2 - u[0] * 2.5]], 0.9 * scale, 0.0006);
        }
    }
    (b.rise, b.round) = old;
}
