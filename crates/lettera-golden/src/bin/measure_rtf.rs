//! `measure_rtf`: times `lettera_formats::rtf::read` on files of n and 4n units of each form, in release:
//! `cargo run --release -p lettera-golden --bin measure_rtf`. The time grows with the size of the file
//! if the ratio is about 4.

use std::time::Instant;

const HEAD: &str = r"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Arial;}}{\stylesheet{\s1\outlinelevel0 heading 1;}}";
const LISTS: &str = r"{\*\listtable{\list\listtemplateid1{\listlevel\levelnfc0\levelstartat1{\leveltext\'02\'00.;}{\levelnumbers\'01;}}{\listlevel\levelnfc4\levelstartat1{\leveltext\'02\'01);}{\levelnumbers\'01;}}\listid10}}{\*\listoverridetable{\listoverride\listid10\listoverridecount0\ls1}}";
const PNG: &str = "89504e470d0a1a0a0000000d49484452";

fn paragraphs(n: usize) -> String {
    let mut s = format!("{HEAD}\n");
    for i in 0..n {
        s.push_str(&format!("\\pard Paragraph {i} with {{\\b bold}} and {{\\i italic}} text.\\par\n"));
    }
    s.push('}');
    s
}

fn headings_and_marks(n: usize) -> String {
    let mut s = format!("{HEAD}\n");
    for i in 0..n {
        s.push_str(&format!("\\pard\\s1 Heading {i}\\par\\pard\\plain {{\\ul a}}{{\\super b}}{{\\sub c}} text\\par\n"));
    }
    s.push('}');
    s
}

fn table_rows(n: usize) -> String {
    let mut s = format!("{HEAD}\n");
    for i in 0..n {
        s.push_str(&format!("\\trowd\\cellx3000\\cellx6000\\cellx9000\\pard\\intbl a{i}\\cell b\\cell c\\cell\\row\n"));
    }
    s.push_str("\\pard end\\par}");
    s
}

fn table_columns(n: usize) -> String {
    let mut s = format!("{HEAD}\n");
    for r in 0..4 {
        s.push_str("\\trowd");
        for c in 0..n {
            s.push_str(&format!("\\cellx{}", 100 * (c + 1) + r));
        }
        s.push_str("\\pard\\intbl");
        for c in 0..n {
            s.push_str(&format!(" {c}\\cell"));
        }
        s.push_str("\\row\n");
    }
    s.push_str("\\pard end\\par}");
    s
}

fn table_merged(n: usize) -> String {
    let mut s = format!("{HEAD}\n");
    for r in 0..n {
        let merge = if r == 0 { "\\clvmgf" } else { "\\clvmrg" };
        s.push_str(&format!("\\trowd{merge}\\cellx3000\\cellx6000\\pard\\intbl x\\cell y\\cell\\row\n"));
    }
    s.push_str("\\pard end\\par}");
    s
}

fn list(n: usize) -> String {
    let mut s = format!("{HEAD}{LISTS}\n");
    for i in 0..n {
        s.push_str(&format!("\\pard\\ls1\\ilvl{} item {i}\\par\n", i % 2));
    }
    s.push('}');
    s
}

fn long_paragraph(n: usize) -> String {
    let mut s = format!("{HEAD}\n\\pard ");
    for i in 0..n {
        s.push_str(&format!("word{i} {{\\b b}} "));
    }
    s.push_str("\\par}");
    s
}

fn nested_groups(n: usize) -> String {
    let mut s = format!("{HEAD}\n");
    s.push_str(&"{\\b ".repeat(n));
    s.push_str("deep");
    s.push_str(&"}".repeat(n));
    s.push_str("\\par}");
    s
}

fn images(n: usize) -> String {
    let mut s = format!("{HEAD}\n");
    for _ in 0..n {
        s.push_str(&format!("\\pard {{\\pict\\pngblip {PNG}}}\\par\n"));
    }
    s.push('}');
    s
}

fn one_big_picture(n: usize) -> String {
    let mut s = format!("{HEAD}\n{{\\pict\\pngblip 89504e470d0a1a0a");
    for _ in 0..n {
        s.push_str("0102030405060708090a0b0c0d0e0f10\n");
    }
    s.push_str("}\\par}");
    s
}

fn footnotes(n: usize) -> String {
    let mut s = format!("{HEAD}\n\\pard ");
    for i in 0..n {
        s.push_str(&format!("text{i}{{\\footnote note {i}}} "));
    }
    s.push_str("\\par}");
    s
}

fn links(n: usize) -> String {
    let mut s = format!("{HEAD}\n\\pard ");
    for i in 0..n {
        s.push_str(&format!("{{\\field{{\\*\\fldinst HYPERLINK \"https://e.org/{i}\"}}{{\\fldrslt link {i}}}}} "));
    }
    s.push_str("\\par}");
    s
}

fn styles(n: usize) -> String {
    let mut s = String::from(r"{\rtf1\ansi{\stylesheet{\s1000\outlinelevel1 Root;}");
    for i in 1001..1001 + n {
        s.push_str(&format!("{{\\s{i}\\sbasedon{} S{i};}}", i - 1));
    }
    s.push_str(&format!("}}\\pard\\s{} last\\par}}", 1000 + n));
    s
}

/// One row of n cells and n rows of one.
fn table_uneven(n: usize) -> String {
    let mut s = format!("{HEAD}\n\\trowd");
    for c in 0..n {
        s.push_str(&format!("\\cellx{}", 100 * (c + 1)));
    }
    s.push_str(&"\\pard\\intbl a\\cell".repeat(n));
    s.push_str("\\row");
    s.push_str(&"\\trowd\\cellx100\\pard\\intbl a\\cell\\row\n".repeat(n));
    s.push('}');
    s
}

/// A field with a long address and many results.
fn field_results(n: usize) -> String {
    let results = "{\\fldrslt x}".repeat(n);
    format!("{HEAD}\n{{\\field{{\\*\\fldinst HYPERLINK \"https://e.org/{}\"}}{results}}}\\par}}", "a".repeat(n))
}

fn list_overrides(n: usize) -> String {
    let text = "\\'01".repeat(254);
    let level = format!("{{\\listlevel\\levelnfc0{{\\leveltext\\'ff{text};}}{{\\levelnumbers\\'01;}}}}");
    let mut s = format!("{HEAD}{{\\*\\listtable{{\\list{}\\listid1}}}}{{\\*\\listoverridetable", level.repeat(9));
    for i in 0..n {
        s.push_str(&format!("{{\\listoverride\\listid1{{\\lfolevel\\levelstartat2}}\\ls{i}}}"));
    }
    s.push_str("}\\pard\\ls1 a\\par}");
    s
}

fn median_ms(src: &str) -> f64 {
    let mut times: Vec<f64> = (0..5)
        .map(|_| {
            let t = Instant::now();
            let imported = lettera_formats::rtf::read(src.as_bytes(), "a").unwrap_or_else(|e| panic!("{e}"));
            std::hint::black_box(&imported);
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[2]
}

fn main() {
    type Form = (&'static str, fn(usize) -> String, usize);
    let forms: [Form; 16] = [
        ("paragraphs", paragraphs, 5_000),
        ("headings and marks", headings_and_marks, 5_000),
        ("table rows", table_rows, 5_000),
        ("table columns (x4 rows)", table_columns, 1_000),
        ("table merged in a column", table_merged, 5_000),
        ("list items", list, 5_000),
        ("one long paragraph", long_paragraph, 20_000),
        ("nested groups", nested_groups, 5_000),
        ("images", images, 2_000),
        ("one big picture", one_big_picture, 20_000),
        ("footnotes", footnotes, 5_000),
        ("links", links, 5_000),
        ("styles based on one another", styles, 5_000),
        ("table with uneven rows", table_uneven, 500),
        ("results of one field", field_results, 5_000),
        ("list overrides", list_overrides, 5_000),
    ];
    println!("{:<28} {:>8} {:>10} {:>10} {:>7}", "form", "n", "n (ms)", "4n (ms)", "ratio");
    for (name, make, n) in forms {
        let a = median_ms(&make(n));
        let b = median_ms(&make(4 * n));
        println!("{name:<28} {n:>8} {a:>10.2} {b:>10.2} {:>7.2}", b / a.max(0.001));
    }
}
