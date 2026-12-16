//! Equations: native `PowerPoint` math (Office Math, `a14:m` in the
//! paragraph) built from the equation's content, where typst set it. A
//! display equation is a centred math paragraph in a box of its own, an
//! equation in a line sits in the line's text. Each shape that holds math
//! is in `mc:AlternateContent`, with a fallback for readers without it.

mod support;

use support::{Deck, M, compile_str, deck_str, elements, export, package, texts};
use typst_pptx::IssueKind;

const PAGE: &str = "#set page(width: 960pt, height: 540pt, margin: 48pt)\n\
                    #set text(size: 24pt)\n";

/// The deck for `body` on a slide-sized page, checked well formed.
fn deck(body: &str) -> Deck {
    let source = format!("{PAGE}{body}");
    let pptx = export(&compile_str(&source));
    package::assert_valid(&pptx.bytes, &source);
    Deck::new(pptx)
}

/// The Office Math of the slide's equations (`m:oMath`), in order.
fn equations(slide: &str) -> Vec<String> {
    elements(slide, "m:oMath")
}

/// The one equation on slide 1.
fn equation(deck: &Deck) -> String {
    let slide = deck.slide(1);
    let found = equations(&slide);
    assert_eq!(found.len(), 1, "{slide}");
    found.into_iter().next().unwrap()
}

/// The text of the math runs (`m:t`) in `xml`, joined.
fn math_text(xml: &str) -> String {
    elements(xml, "m:t")
        .iter()
        .map(|t| {
            let inner = &t[t.find('>').unwrap() + 1..t.rfind('<').unwrap()];
            inner.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
        })
        .collect()
}

/// The math text of the `m:<tag>` argument of `xml`'s first `m:<parent>`.
fn arg(xml: &str, parent: &str, tag: &str) -> String {
    let parent = &elements(xml, &format!("m:{parent}"))[0];
    let wrapped = format!("<root xmlns:m=\"{M}\" xmlns:a=\"{A}\">{parent}</root>");
    let doc = roxmltree::Document::parse(&wrapped).expect("the math parses");
    let node = doc
        .root_element()
        .first_element_child()
        .and_then(|p| p.children().find(|c| c.has_tag_name((M, tag))))
        .unwrap_or_else(|| panic!("no m:{tag} in {parent}"));
    node.descendants()
        .filter(|n| n.has_tag_name((M, "t")))
        .filter_map(|n| n.text())
        .collect()
}

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

#[test]
fn a_fraction_is_stacked_math() {
    let math = equation(&deck("$ x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a) $"));
    assert_eq!(elements(&math, "m:f").len(), 1, "{math}");
    // A vertical fraction is OMML's default bar fraction.
    assert!(!math.contains("<m:type"), "{math}");
    assert_eq!(arg(&math, "f", "num"), "−𝑏±𝑏2−4𝑎𝑐");
    assert_eq!(arg(&math, "f", "den"), "2𝑎");
    // The root and the square in the numerator, in its order.
    let num = &elements(&math, "m:num")[0];
    assert!(num.find("<m:rad>").unwrap() < num.find("<m:sSup>").unwrap(), "{num}");
}

#[test]
fn scripts_are_raised_and_lowered() {
    let math = equation(&deck("$ x_i^2 + y^n + z_k $"));
    assert_eq!(arg(&math, "sSubSup", "e"), "𝑥");
    assert_eq!(arg(&math, "sSubSup", "sub"), "𝑖");
    assert_eq!(arg(&math, "sSubSup", "sup"), "2");
    assert_eq!(arg(&math, "sSup", "sup"), "𝑛");
    assert_eq!(arg(&math, "sSub", "sub"), "𝑘");
    // A quoted subscript is upright text, as typst sets it.
    let math = equation(&deck(r#"$ "SS"_"res" $"#));
    let sub = &elements(&math, "m:sub")[0];
    assert!(sub.contains(r#"<m:sty m:val="p"/>"#), "{sub}");
}

#[test]
fn roots_with_and_without_an_index() {
    let math = equation(&deck("$ sqrt(x) + root(3, y) $"));
    let roots = elements(&math, "m:rad");
    assert_eq!(roots.len(), 2, "{math}");
    assert!(roots[0].contains(r#"<m:degHide m:val="1"/>"#), "{}", roots[0]);
    assert_eq!(math_text(&roots[0]), "𝑥");
    assert!(!roots[1].contains("degHide"), "{}", roots[1]);
    assert_eq!(arg(&roots[1], "rad", "deg"), "3");
    assert_eq!(arg(&roots[1], "rad", "e"), "𝑦");
}

#[test]
fn a_sum_takes_its_limits_and_what_it_sums() {
    // In a display equation, below and above it.
    let math = equation(&deck("$ sum_(i=1)^n x_i = S $"));
    let nary = &elements(&math, "m:nary")[0];
    assert!(nary.contains(r#"<m:chr m:val="∑"/>"#), "{nary}");
    assert!(nary.contains(r#"<m:limLoc m:val="undOvr"/>"#), "{nary}");
    assert_eq!(arg(nary, "nary", "sub"), "𝑖=1");
    assert_eq!(arg(nary, "nary", "sup"), "𝑛");
    // It sums what follows it, up to the relation.
    assert_eq!(arg(nary, "nary", "e"), "𝑥𝑖");
    assert!(math_text(&math).ends_with("=𝑆"), "{math}");
    // In a line, as scripts; an integral's always.
    let math = equation(&deck("Sum $sum_(i=1)^n x_i$."));
    assert!(math.contains(r#"<m:limLoc m:val="subSup"/>"#), "{math}");
    let math = equation(&deck("$ integral_0^1 f(x) dif x $"));
    assert!(math.contains(r#"<m:chr m:val="∫"/>"#), "{math}");
    assert!(math.contains(r#"<m:limLoc m:val="subSup"/>"#), "{math}");
    // `lim` takes its limit below.
    let math = equation(&deck("$ lim_(x -> 0) x = 0 $"));
    assert_eq!(arg(&math, "limLow", "e"), "lim");
    assert_eq!(arg(&math, "limLow", "lim"), "𝑥→0");
}

#[test]
fn accents_delimiters_and_matrices() {
    let math = equation(&deck("$ hat(beta) = (X^top X)^(-1) X^top y $"));
    let accent = &elements(&math, "m:acc")[0];
    assert!(accent.contains("<m:chr m:val=\"\u{302}\"/>"), "{accent}");
    assert_eq!(arg(accent, "acc", "e"), "𝛽");
    // The parentheses are delimiters around their content, raised to −1.
    let sup = &elements(&math, "m:sSup")[0];
    assert!(sup.contains(r#"<m:begChr m:val="("/><m:endChr m:val=")"/>"#), "{sup}");
    assert_eq!(arg(sup, "d", "e"), "𝑋⊤𝑋");

    let math = equation(&deck("$ mat(1, 2; 3, 4) + vec(a, b) + cases(1 & x > 0, 0) $"));
    let matrices = elements(&math, "m:m");
    assert_eq!(matrices.len(), 2, "{math}");
    assert_eq!(elements(&matrices[0], "m:mr").len(), 2);
    assert!(matrices[0].contains(r#"<m:count m:val="2"/>"#), "{}", matrices[0]);
    assert_eq!(elements(&matrices[1], "m:mr").len(), 2);
    let cases = &elements(&math, "m:eqArr")[0];
    assert_eq!(elements(cases, "m:e").len(), 2, "{cases}");
    assert!(math.contains(r#"<m:begChr m:val="{"/><m:endChr m:val=""/>"#), "{math}");
}

#[test]
fn a_display_equation_is_a_centred_math_paragraph_of_its_own() {
    let deck = deck("= Title\n$ a^2 + b^2 = c^2 $\nAfter.");
    let slide = deck.slide(1);
    let paragraph = elements(&slide, "mc:Choice")
        .into_iter()
        .flat_map(|choice| elements(&choice, "a:p"))
        .find(|p| p.contains("<a14:m"))
        .unwrap_or_else(|| panic!("no math paragraph in {slide}"));
    assert!(paragraph.contains("<m:oMathPara>"), "{paragraph}");
    assert!(paragraph.contains(r#"<m:jc m:val="centerGroup"/>"#), "{paragraph}");
    assert!(paragraph.contains(r#"<a:pPr algn="ctr"/>"#), "{paragraph}");
    // Nothing but the equation in its box.
    assert_eq!(texts(&paragraph), "");
    assert!(!deck.all_text().contains("Title After"), "{}", deck.all_text());
    // The math runs are set in the text's size, in PowerPoint's math font.
    let run = &elements(&paragraph, "m:r")[0];
    assert!(run.contains(r#"sz="2400""#), "{run}");
    assert!(run.contains(r#"<a:latin typeface="Cambria Math"/>"#), "{run}");
    // No issue: the equation is PowerPoint's own.
    assert!(deck.report.issues.iter().all(|i| i.kind != IssueKind::Math));
}

#[test]
fn an_equation_in_a_line_stays_in_its_text() {
    let deck = deck("Euler: $e^(i pi) + 1 = 0$ and more.");
    let slide = deck.slide(1);
    let choice = &elements(&slide, "mc:Choice")[0];
    let paragraph = &elements(choice, "a:p")[0];
    assert!(paragraph.contains("<a14:m"), "{paragraph}");
    assert!(!paragraph.contains("<m:oMathPara>"), "{paragraph}");
    // Between the text before and after it, in one paragraph.
    let before = paragraph.find("Euler:").unwrap();
    let math = paragraph.find("<a14:m").unwrap();
    let after = paragraph.find(" and more.").unwrap();
    assert!(before < math && math < after, "{paragraph}");
    assert_eq!(math_text(paragraph), "𝑒𝑖𝜋+1=0");
}

#[test]
fn readers_without_office_math_get_a_fallback() {
    let deck = deck("$ x = 1 / 2 $\nInline $x^2$ here.");
    let slide = deck.slide(1);
    let alternates = elements(&slide, "mc:AlternateContent");
    assert_eq!(alternates.len(), 2, "{slide}");
    for alternate in &alternates {
        let choice = &elements(alternate, "mc:Choice")[0];
        assert!(choice.contains(r#"Requires="a14""#), "{choice}");
        // The fallback is the same shape: the same id.
        let ids: Vec<&str> = alternate
            .match_indices("<p:cNvPr id=\"")
            .map(|(i, _)| alternate[i + 13..].split('"').next().unwrap())
            .collect();
        assert_eq!(ids.len(), 2, "{alternate}");
        assert_eq!(ids[0], ids[1], "{alternate}");
    }
    // A display equation's is a picture of it as typst drew it.
    let display = &elements(&alternates[0], "mc:Fallback")[0];
    assert!(display.contains("<p:pic>"), "{display}");
    assert!(deck.parts_under("ppt/media/").iter().any(|m| m.ends_with(".png")));
    // An equation in a line's is its text, the script raised.
    let inline = &elements(&alternates[1], "mc:Fallback")[0];
    assert!(!inline.contains("<a14:m"), "{inline}");
    assert_eq!(texts(inline), "Inline 𝑥2 here.");
    let raised = elements(inline, "a:r")
        .into_iter()
        .find(|r| texts(r) == "2")
        .unwrap_or_else(|| panic!("no run 2 in {inline}"));
    assert!(raised.contains(r#"baseline="30000""#), "{raised}");
}

#[test]
fn a_numbered_equation_keeps_its_number() {
    let deck = deck("#set math.equation(numbering: \"(1)\")\n$ E = m c^2 $");
    let slide = deck.slide(1);
    let math = equation(&deck);
    assert_eq!(math_text(&math), "𝐸=𝑚𝑐2");
    // The number is text beside it, not math.
    let number = support::shape_with(&slide, "(1)");
    assert!(!number.contains("<a14:m"), "{number}");
}

#[test]
fn what_office_math_cant_hold_falls_back() {
    // A display equation: a picture of it, where typst drew it.
    let deck = deck("$ x + #box(rect(width: 8pt, height: 8pt)) $");
    let slide = deck.slide(1);
    assert!(equations(&slide).is_empty(), "{slide}");
    assert_eq!(elements(&slide, "p:pic").len(), 1, "{slide}");
    assert!(!slide.contains("mc:AlternateContent"), "{slide}");
    let issue = deck.report.issues.iter().find(|i| i.kind == IssueKind::Math);
    let issue = issue.unwrap_or_else(|| panic!("{:?}", deck.report.issues));
    assert!(issue.message.contains("picture"), "{}", issue.message);
    assert!(issue.message.contains("box"), "{}", issue.message);

    // In a line: its glyphs as text, as before.
    let deck =
        deck_str(&format!("{PAGE}Text $x #box(rect(width: 4pt, height: 4pt))$ end."));
    let slide = deck.slide(1);
    assert!(equations(&slide).is_empty(), "{slide}");
    assert!(texts(&slide).contains('𝑥'), "{slide}");
    assert!(deck.report.issues.iter().any(|i| i.kind == IssueKind::Math));
}

#[test]
fn equations_in_a_placeholder_are_math_too() {
    let source = "#import \"/templates/slides.typ\": *\n#show: deck\n\
                  #title-and-content[Math][Inline $a/b$ and\n$ sum_(k=1)^n k = (n (n+1)) / 2 $]\n";
    let pptx = export(&compile_str(source));
    package::assert_valid(&pptx.bytes, source);
    let deck = Deck::new(pptx);
    let slide = deck.slide(1);
    assert!(!equations(&slide).is_empty(), "{slide}");
    // Each placeholder that holds math has its plain-text fallback.
    for fallback in elements(&slide, "mc:Fallback") {
        assert!(!fallback.contains("<a14:m"), "{fallback}");
    }
    assert!(deck.all_text().contains("Inline"), "{}", deck.all_text());
}

#[test]
fn equations_in_table_cells_are_math_too() {
    let deck = deck("#table(columns: 2, [Area], [$pi r^2$], [Ratio], [$a / b$])");
    let slide = deck.slide(1);
    let table = &elements(&slide, "mc:Choice")[0];
    assert!(table.contains("<a:tbl>"), "{table}");
    assert_eq!(equations(table).len(), 2, "{table}");
    let fallback = &elements(&slide, "mc:Fallback")[0];
    assert!(fallback.contains("<a:tbl>") && !fallback.contains("<a14:m"), "{fallback}");
    assert!(texts(fallback).contains("𝜋𝑟2"), "{fallback}");
}

#[test]
fn an_equation_typst_wraps_keeps_its_lines() {
    // typst breaks the equation across two lines of the paragraph: it stays
    // as its glyphs, line by line, in a box on the slide, in text order.
    let deck = deck(
        "The loss we minimise over all the parameters of the model is \
         $L(theta) = sum_(i=1)^n (y_i - f(x_i; theta))^2 + lambda norm(theta)^2 + mu$ \
         and then more words follow here to fill a second line of text.",
    );
    let slide = deck.slide(1);
    assert!(equations(&slide).is_empty(), "{slide}");
    let shape = support::shape_with(&slide, "The loss");
    let (x, _, w, _) = support::frame_pt(&shape);
    assert!(x >= 0.0 && x + w <= 960.0, "{x} {w}");
    let text = texts(&shape);
    assert!(text.find("The loss").unwrap() < text.find('𝜆').unwrap(), "{text}");
    assert!(text.find('𝜆').unwrap() < text.find("and then").unwrap(), "{text}");
    assert!(deck.report.issues.iter().any(|i| i.kind == IssueKind::Math));
}

#[test]
fn an_equation_with_a_line_break_stays_in_its_place() {
    // typst stacks the rows in the line: the rows are an equation array,
    // between the text before and after the equation.
    let deck = deck("Inline with break $a \\ b$ end.");
    let slide = deck.slide(1);
    let choice = &elements(&slide, "mc:Choice")[0];
    let paragraph = &elements(choice, "a:p")[0];
    let before = paragraph.find("Inline with break").unwrap();
    let math = paragraph.find("<a14:m").unwrap();
    let after = paragraph.find(" end.").unwrap();
    assert!(before < math && math < after, "{paragraph}");
    assert_eq!(elements(paragraph, "m:eqArr").len(), 1, "{paragraph}");
    assert_eq!(elements(&slide, "a:p").len(), 2, "{slide}");
}

#[test]
fn spaces_around_quoted_text_stay() {
    let math = equation(&deck(r#"$ cases(1 "if" x > 0) quad x "for all" y $"#));
    let runs = elements(&math, "m:r");
    let quoted = |text: &str| {
        runs.iter()
            .find(|r| math_text(r) == text)
            .unwrap_or_else(|| panic!("no run {text:?} in {math}"))
            .clone()
    };
    // Text with its spaces is normal text, which keeps them.
    assert!(quoted(" if ").contains("<m:nor/>"));
    assert!(quoted(" for all ").contains("<m:nor/>"));
    // Spaces between symbols stay out.
    assert!(!math_text(&math).contains("𝑥 >"), "{math}");
}

#[test]
fn an_alignment_point_aligns_only_rows() {
    let math = equation(&deck("$ a &= b + c $"));
    assert!(!math_text(&math).contains('&'), "{math}");
    let math = equation(&deck("$ a &= b \\ &= c $"));
    assert_eq!(math_text(&elements(&math, "m:eqArr")[0]).matches('&').count(), 2);
}

#[test]
fn office_math_keeps_the_schema_order_and_minimum() {
    // A struck-out cross: up, then down.
    let math = equation(&deck("$ cancel(x, cross: #true) $"));
    let up = math.find("strikeBLTR").unwrap();
    let down = math.find("strikeTLBR").unwrap();
    assert!(up < down, "{math}");
    // Empty matrices, vectors and cases: a row with a cell at least.
    let math = equation(&deck("$ vec() + mat() + cases() $"));
    for matrix in elements(&math, "m:m") {
        let rows = elements(&matrix, "m:mr");
        assert!(!rows.is_empty(), "{matrix}");
        assert!(rows.iter().all(|r| r.contains("<m:e")), "{matrix}");
    }
    let array = &elements(&math, "m:eqArr")[0];
    assert!(array.contains("<m:e"), "{array}");
}

#[test]
fn a_fallback_repeats_only_its_choices_id() {
    let pptx = export(&compile_str(&format!("{PAGE}= Title\n$ x = 1 / 2 $")));
    assert!(package::problems(&pptx.bytes).is_empty());
    // A fallback with another shape's id is a repeated id.
    let parts = support::unzip(&pptx.bytes);
    let slide = String::from_utf8(parts["ppt/slides/slide1.xml"].clone()).unwrap();
    let fallback = slide.find("<mc:Fallback>").unwrap();
    let id = slide[fallback..].find("<p:cNvPr id=\"").unwrap() + fallback + 13;
    let end = slide[id..].find('"').unwrap() + id;
    let bad = format!("{}2{}", &slide[..id], &slide[end..]);
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in &parts {
        out.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .unwrap();
        let data = if name == "ppt/slides/slide1.xml" { bad.as_bytes() } else { data };
        std::io::Write::write_all(&mut out, data).unwrap();
    }
    let bytes = out.finish().unwrap().into_inner();
    let problems = package::problems(&bytes);
    assert!(problems.iter().any(|p| p.contains("used twice")), "{problems:?}");
}

#[test]
fn fractions_in_a_line_stay_math() {
    // A fraction's denominator sits lower, and further left than its
    // numerator: the equation doesn't wrap.
    for (source, num, den) in [
        ("Half is $1/2$ here.", "1", "2"),
        ("And $(a+b)/(c+d)$ end.", "𝑎+𝑏", "𝑐+𝑑"),
        ("Nested $1/(1+1/x)$ fine.", "1", "1+1𝑥"),
    ] {
        let deck = deck(source);
        let math = equation(&deck);
        assert_eq!(arg(&math, "f", "num"), num, "{source}: {math}");
        assert_eq!(arg(&math, "f", "den"), den, "{source}: {math}");
        let slide = deck.slide(1);
        let choice = &elements(&slide, "mc:Choice")[0];
        assert_eq!(elements(choice, "a:p").len(), 1, "{source}: {choice}");
        assert!(deck.report.issues.iter().all(|i| i.kind != IssueKind::Math));
    }
}

/// Whether the deck reports an equation that typst breaks across lines.
fn wrapped(deck: &Deck) -> bool {
    deck.report
        .issues
        .iter()
        .any(|i| i.kind == IssueKind::Math && i.message.contains("breaks across lines"))
}

#[test]
fn stacked_math_in_one_line_stays_math() {
    // Fractions, limits and matrices stack in the line: each equation is
    // in one line, whatever its first piece is and where it starts.
    for (source, count) in [
        ("A $limits(sum)_(i=1, dots, n)^n x_i + 1$ b.", 1),
        ("B $x + display(1/(a+b+c))$ b.", 1),
        ("C $display(x/(a+b+c)) y$ b.", 1),
        ("D $limits(X)_(a + b + c) + y$ b.", 1),
        (r#"E $frac(1, a+b+c, style: "horizontal") + x$ b."#, 1),
        ("F $P = display((a+b)/(c+d))$ and $display(1/2) x$ b.", 2),
        ("$display(1/(a+b+c)) + x$ starts.", 1),
        ("$mat(1, 2; 3, 4) x = y$ starts a line.", 1),
        (r#"$cases(1 "if" x > 0, 0 "otherwise") = f(x)$ starts too."#, 1),
        ("$mat(delim: #none, 1; 100) + x$ and $vec(1, 2, 3) y$ end.", 2),
        (
            "Mid $display(max_(1 <= i <= n)) x_i + 1$ and \
             $underbrace(a+b, \"sum of three terms\") + x$ and \
             $display(1/(a+b+c)) + x$ end.",
            3,
        ),
        (
            "Also $x + display(sum_(i=1)^n i)$ and $display(lim_(n -> oo)) a_n = 0$ \
             and $1/(a+b+c) + x$ end.",
            3,
        ),
        (
            "#set par(leading: 0.1em)\n\
             Tight lines with a tall $display(1/(a+b+c)) + x$ fraction and more words \
             so that the paragraph runs on to a second line of text here.",
            1,
        ),
        ("Tight $1/(a+b+c) + x$ and $x + display((a+b)/(c+d))$ end.", 2),
        ("And $a/b$ too, also $x/y + 1$ and $(a+b)/(c+d)$ and $1/2 x$ end.", 4),
        ("Nested $1/(1+1/x)$ and $binom(n, k)$ and $x^(1/2)$ and $sqrt(1/2)$ fine.", 4),
        // typst puts the equation on the box's second line, its start tag
        // at the end of the first.
        ("#box(width: 200pt)[Some words here $x/(a+b) + y$ end.]", 1),
        ("#box(width: 200pt)[Some words here $x^2 + y$ end.]", 1),
    ] {
        let deck = deck(source);
        let slide = deck.slide(1);
        assert_eq!(equations(&slide).len(), count, "{source}: {slide}");
        assert!(!wrapped(&deck), "{source}: {:?}", deck.report.issues);
    }
}

#[test]
fn equations_typst_wraps_keep_their_lines() {
    // The equation is in two or more lines: at the start of the paragraph,
    // in a box, in a centred paragraph, alone in a box, in a table cell.
    for source in [
        "$L(theta) = sum_(i=1)^n (y_i - f(x_i; theta))^2 + lambda norm(theta)^2 + mu + a + b \
         + c + d + e + f + g + h + i + j + k + l + m + n + o + p + q + r + s$ and then more.",
        "#box(width: 300pt)[$a + b + c + d + e + f + g + h + i + j + k + l + m + n + o + p$ \
         end.]",
        "#set align(center)\n\
         Short lead $L(theta) = sum_(i=1)^n (y_i - f(x_i; theta))^2 + lambda norm(theta)^2 \
         + mu + a + b + c + d + e + f + g + h + i + j + k + l + m + n$ x.",
        "#set align(center)\n\
         #box(width: 200pt)[Lead $a + b + c + d + e + f + g + h + i$ x.]",
        "#box(width: 150pt)[C $display(x/(a+b+c)) = display(y/(a+b+c))$ b.]",
        "#box(width: 150pt)[$display(x/(a+b+c)) = display(y/(a+b+c))$]",
        "#table(columns: (150pt,), [$display(x/(a+b+c)) = display(y/(a+b+c))$])",
    ] {
        let deck = deck(source);
        let slide = deck.slide(1);
        assert!(equations(&slide).is_empty(), "{source}: {slide}");
        assert!(wrapped(&deck), "{source}: {:?}", deck.report.issues);
        // Its glyphs stay, line by line.
        assert!(texts(&slide).contains('𝑎'), "{source}: {slide}");
    }
}

#[test]
fn equations_in_a_line_with_breaks_and_hidden_parts_stay_in_place() {
    // Rows typst stacks in the line, content Office Math can't hold (its
    // glyphs), and an attached operator with spacing: none of them wraps.
    let deck = deck(
        "Inline with break $a \\ b$ end. $#hide[x] + y$ and \
         $stretch(=)^\"def\" class(\"relation\", x) thin med thick quad wide$.",
    );
    let slide = deck.slide(1);
    assert_eq!(equations(&slide).len(), 2, "{slide}");
    assert!(!wrapped(&deck), "{:?}", deck.report.issues);
    let choice = &elements(&slide, "mc:Choice")[0];
    let paragraph = &elements(choice, "a:p")[0];
    let first = paragraph.find("<a14:m").unwrap();
    assert!(paragraph.find("Inline with break").unwrap() < first, "{paragraph}");
    assert!(first < paragraph.find(" end.").unwrap(), "{paragraph}");
}

#[test]
fn adversarial_equations_stay_where_typst_set_them() {
    let source = "#set text(size: 14pt)\n\
        = Adversarial\n\
        $ \"<a:rPr/> & </m:t> ]]>\" + \"a\\u{1}b\\u{FFFE}c\" + \" lead\" + x #h(1fr) y \
        #h(-3pt) z #h(3000em) $\n\
        $ mat(delim: #none, 1; 2) + mat(augment: #1, 1, 2; 3, 4) $\n\
        $ lr(( a \\ b )) $\n\
        Inline with break $a \\ b$ end. $#hide[x] + y$ and \
        $stretch(=)^\"def\" class(\"relation\", x) thin med thick quad wide$.\n\
        $ #text(size: 30pt)[$x$] + #text(fill: red)[y] + #[$z^2$] + mat(1, 2; 3) + vec() \
        + cases() + mat() $\n\
        #rotate(20deg)[$ a/b $]\n\
        #scale(200%)[$x^2$]\n\
        #place(top + right)[$ p/q $]\n\
        $ sum_(i=1)^n $\n\
        $ ∫ + ∑ + product_i^n = lim_n $\n";
    let deck = deck(source);
    let slide = deck.slide(1);
    // All but the one with a term in a size and a colour of its own.
    assert_eq!(equations(&slide).len(), 8, "{slide}");
    assert!(!wrapped(&deck), "{:?}", deck.report.issues);
}

/// A shape that links: where it goes, whether it jumps to a slide, and
/// its frame in pt.
type LinkShape = (String, bool, (f64, f64, f64, f64));

/// The shapes on slide `n` that a click follows (`p:cNvPr/a:hlinkClick`):
/// where each goes (its relationship's target), whether it jumps to a
/// slide, and its frame in pt.
fn link_shapes(deck: &Deck, n: usize) -> Vec<LinkShape> {
    let rels = deck.slide_rels(n);
    support::shapes(&deck.slide(n))
        .into_iter()
        .filter_map(|sp| {
            let c_nv_pr = elements(&sp, "p:cNvPr").into_iter().next()?;
            let click = elements(&c_nv_pr, "a:hlinkClick").into_iter().next()?;
            let id = click.split("r:id=\"").nth(1)?.split('"').next()?.to_string();
            let target = rels
                .split("<Relationship ")
                .find(|r| r.contains(&format!("Id=\"{id}\"")))
                .and_then(|r| r.split("Target=\"").nth(1))
                .and_then(|r| r.split('"').next())
                .unwrap_or_else(|| panic!("no relationship {id} in {rels}"))
                .to_string();
            // Clear, so the math or the picture under it shows.
            assert!(sp.contains(r#"<a:alpha val="0"/>"#), "{sp}");
            assert!(texts(&sp).is_empty(), "{sp}");
            Some((target, click.contains("hlinksldjump"), support::frame_pt(&sp)))
        })
        .collect()
}

/// Asserts that each shape on slide `n` a click follows comes after
/// every text box that holds math in the slide's shape tree: over it, so
/// a click in a slide show reaches it.
fn links_over_math(deck: &Deck, n: usize) {
    let slide = deck.slide(n);
    let shapes = support::shapes(&slide);
    let links = |sp: &String| {
        elements(sp, "p:cNvPr")
            .first()
            .is_some_and(|c| c.contains("<a:hlinkClick"))
    };
    let math = shapes.iter().rposition(|sp| sp.contains("<a14:m"));
    let link = shapes.iter().position(links);
    let (Some(math), Some(link)) = (math, link) else {
        panic!("no math or no shape that links on slide {n}: {slide}");
    };
    assert!(link > math, "a shape that links is under the math: {slide}");
}

#[test]
fn an_equation_in_a_link_is_math_under_a_shape_that_links() {
    // In a line or on its own: math, with a clear shape over it that
    // goes where the link goes; Office Math itself holds no link.
    let deck = deck(
        "See #link(\"https://example.com\")[$x^2 + 1$] here.\n\
         #link(\"https://example.org\")[$ a / b $]",
    );
    let slide = deck.slide(1);
    let found = equations(&slide);
    assert_eq!(found.len(), 2, "{slide}");
    assert!(found.iter().all(|math| !math.contains("hlinkClick")), "{slide}");
    assert_eq!(arg(&found[1], "f", "num"), "𝑎");
    assert!(math_issues(&deck).is_empty(), "{:?}", math_issues(&deck));
    let links = link_shapes(&deck, 1);
    let targets: Vec<&str> = links.iter().map(|(t, ..)| t.as_str()).collect();
    assert_eq!(targets, ["https://example.com", "https://example.org"]);
    // Each as wide and tall as what typst drew of the equation.
    let (_, _, (_, y1, w1, h1)) = links[0];
    let (_, _, (_, y2, w2, h2)) = links[1];
    assert!(w1 > 30.0 && w1 < 80.0 && h1 > 15.0 && h1 < 40.0, "{links:?}");
    assert!(w2 > 5.0 && w2 < 30.0 && h2 > 30.0 && y2 > y1 + h1, "{links:?}");
    links_over_math(&deck, 1);
    // Outside a link, an equation has no shape that links.
    let deck = self::deck("$ x^2 $");
    assert!(link_shapes(&deck, 1).is_empty(), "{}", deck.slide(1));
}

#[test]
fn a_link_in_an_equation_keeps_its_link() {
    // A display equation with a link inside it is math, with a clear
    // shape over what typst links, not over the rest.
    let deck = deck("$ a + #link(\"https://example.com\")[$b^2$] = c $");
    let math = equation(&deck);
    assert_eq!(math_text(&math), "𝑎+𝑏2=𝑐");
    assert!(math_issues(&deck).is_empty(), "{:?}", math_issues(&deck));
    let links = link_shapes(&deck, 1);
    assert_eq!(links.len(), 1, "{}", deck.slide(1));
    let (target, jump, (x, _, w, _)) = &links[0];
    assert_eq!((target.as_str(), *jump), ("https://example.com", false));
    assert!(*w < 30.0 && *x > 450.0, "{links:?}");

    // Styled apart (a link coloured by a show rule), the equation is a
    // picture of it, with the shape over what typst links.
    let deck = self::deck(
        "#show link: set text(fill: blue)\n\
         $ a + #link(\"https://example.com\")[$b^2$] = c $",
    );
    assert!(equations(&deck.slide(1)).is_empty(), "{}", deck.slide(1));
    assert!(deck.slide(1).contains("<p:pic>"), "{}", deck.slide(1));
    let links = link_shapes(&deck, 1);
    assert_eq!(links.len(), 1, "{}", deck.slide(1));
    assert!(links[0].2.2 < 30.0, "{links:?}");

    // In a line, where its glyphs stay text, the glyphs keep the link.
    let deck = self::deck(
        "#show link: set text(fill: blue)\n\
         See $a + #link(\"https://example.com\")[$b$]$ here.",
    );
    assert!(link_shapes(&deck, 1).is_empty(), "{}", deck.slide(1));
    let run = elements(&deck.slide(1), "a:r")
        .into_iter()
        .find(|r| texts(r).contains('𝑏'))
        .unwrap_or_else(|| panic!("no run 𝑏 in {}", deck.slide(1)));
    assert!(run.contains("<a:hlinkClick"), "{run}");
}

#[test]
fn an_equation_that_links_to_a_slide_stays_math() {
    // A fraction that jumps to another slide: stacked math, as typst
    // set it, under a clear shape that jumps there.
    let deck = deck("See #link(<two>)[$1/2$] for the half.\n#pagebreak()\n= Two <two>");
    let math = equation(&deck);
    assert_eq!(elements(&math, "m:f").len(), 1, "{math}");
    for run in elements(&math, "m:r") {
        assert!(run.contains(r#"sz="2400""#), "{run}");
    }
    let links = link_shapes(&deck, 1);
    assert_eq!(links.len(), 1, "{}", deck.slide(1));
    assert_eq!((links[0].0.as_str(), links[0].1), ("slide2.xml", true));
    assert!(math_issues(&deck).is_empty(), "{:?}", math_issues(&deck));
    links_over_math(&deck, 1);

    // A link to the slide it is on is left off, and its clear shape
    // with it: in a list item and in a table's cell.
    for body in [
        "- item #link(<self>)[$a/b$] <self>",
        "#table(columns: 2, [#link(<self>)[$1/2$]], [cell]) <self>",
    ] {
        let deck = self::deck(body);
        let slide = deck.slide(1);
        assert_eq!(equations(&slide).len(), 1, "{body}: {slide}");
        assert!(!slide.contains("hlinkClick"), "{body}: {slide}");
        assert!(!slide.contains(r#"<a:alpha val="0"/>"#), "{body}: {slide}");
    }
}

#[test]
fn an_equation_in_an_outline_entry_or_a_reference_stays_math() {
    // The outline lists a heading with an equation, and a reference's
    // supplement holds one: each is math, without the jump in it, and the
    // text around it keeps the jump to the heading's slide.
    let deck = deck(
        "#set heading(numbering: \"1.\")\n\
         #outline()\n#pagebreak()\n\
         == Sub $a+b$ <sub>\n#pagebreak()\n\
         See @sub[Part $c^2$].",
    );
    assert!(
        deck.report.issues.iter().all(|i| i.kind != IssueKind::Math),
        "{:?}",
        deck.report.issues
    );
    for (n, word, to) in [(1, "Sub", "slide2.xml"), (3, "Part", "slide2.xml")] {
        let slide = deck.slide(n);
        let found = equations(&slide);
        assert_eq!(found.len(), 1, "{slide}");
        assert!(!found[0].contains("hlinkClick"), "{}", found[0]);
        let rels = deck.slide_rels(n);
        let id = rels
            .split("<Relationship ")
            .find(|r| r.contains(&format!("Target=\"{to}\"")))
            .and_then(|r| r.split("Id=\"").nth(1))
            .and_then(|r| r.split('"').next())
            .unwrap_or_else(|| panic!("no relationship to {to} in {rels}"));
        let run = elements(&slide, "a:r")
            .into_iter()
            .find(|r| texts(r).contains(word))
            .unwrap_or_else(|| panic!("no run {word} in {slide}"));
        assert!(run.contains(&format!("<a:hlinkClick r:id=\"{id}\"")), "{run}");
        // A clear shape over the equation jumps there too.
        let links = link_shapes(&deck, n);
        assert!(links.iter().any(|(t, jump, _)| t == to && *jump), "{links:?}");
    }
}

#[test]
fn text_styled_inside_an_equation_stays_as_typst_drew_it() {
    // A term in another colour: Office Math sets an equation in one, so a
    // display equation is a picture of it, as typst drew it.
    let deck = deck("$ x + #text(fill: red)[y] = z^2 $");
    let slide = deck.slide(1);
    assert!(equations(&slide).is_empty(), "{slide}");
    assert_eq!(elements(&slide, "p:pic").len(), 1, "{slide}");
    let issue = deck.report.issues.iter().find(|i| i.kind == IssueKind::Math);
    let issue = issue.unwrap_or_else(|| panic!("{:?}", deck.report.issues));
    assert!(issue.message.contains("colour"), "{}", issue.message);

    // In a line: its glyphs, each in its own colour, as before.
    let deck = deck_str(&format!("{PAGE}Text $x + #text(fill: red)[y]$ end."));
    let slide = deck.slide(1);
    assert!(equations(&slide).is_empty(), "{slide}");
    let red = elements(&slide, "a:r")
        .into_iter()
        .find(|r| texts(r).contains('y'))
        .unwrap_or_else(|| panic!("no run y in {slide}"));
    assert!(red.contains(r#"<a:srgbClr val="FF4136"/>"#), "{red}");
    let x = elements(&slide, "a:r")
        .into_iter()
        .find(|r| texts(r).contains('𝑥'))
        .unwrap_or_else(|| panic!("no run 𝑥 in {slide}"));
    assert!(!x.contains("FF4136"), "{x}");

    // A term at a size of its own: the equation is not set at that size.
    let source = "#set page(width: 960pt, height: 540pt, margin: 48pt)\n\
                  $ a + #text(size: 20pt)[b] = c $\n\
                  $ a + b = c $";
    let pptx = export(&compile_str(source));
    package::assert_valid(&pptx.bytes, source);
    let deck = Deck::new(pptx);
    let slide = deck.slide(1);
    // Only the plain equation is math, at the text's 11pt.
    let math = equations(&slide);
    assert_eq!(math.len(), 1, "{slide}");
    assert_eq!(math_text(&math[0]), "𝑎+𝑏=𝑐");
    for run in elements(&math[0], "m:r") {
        assert!(run.contains(r#"sz="1100""#), "{run}");
    }
    assert!(!slide.contains(r#"sz="2000""#), "{slide}");
    assert_eq!(elements(&slide, "p:pic").len(), 2, "{slide}");
    let issue = deck.report.issues.iter().find(|i| i.kind == IssueKind::Math);
    let issue = issue.unwrap_or_else(|| panic!("{:?}", deck.report.issues));
    assert!(issue.message.contains("size"), "{}", issue.message);

    // Styles Office Math has (bold, a math font's letters) stay math.
    let math = equation(&self::deck("$ bold(A) + upright(B) + cal(C) + display(x) $"));
    assert_eq!(math_text(&math), "𝑨+B+𝒞︀+𝑥");
}

#[test]
fn a_numbered_equation_s_number_is_the_number_typst_set() {
    // Text in another face in the equation is the equation's, not its
    // number.
    let deck = deck(
        "#set math.equation(numbering: \"(1)\")\n\
         $ v = 3 #text(font: \"Libertinus Serif\")[units] $\n\
         $ w = 4 \"дм\" $\n\
         #set math.equation(number-align: left)\n\
         $ y = x^2 $",
    );
    let slide = deck.slide(1);
    let all = deck.all_text();
    for number in ["(1)", "(2)", "(3)"] {
        let shape = support::shape_with(&slide, number);
        assert!(!shape.contains("<a14:m"), "{shape}");
        assert_eq!(all.matches(number).count(), 1, "{all}");
    }
    // Each word once: in the equation, not as a number of its own.
    assert_eq!(all.matches("units").count(), 0, "{all}");
    for shape in support::shapes(&slide) {
        let text = texts(&shape);
        assert!(!text.contains("units") && !text.contains("дм"), "{shape}");
    }
    // The second and third are math; the number left of the third.
    let math = equations(&slide);
    assert_eq!(math.len(), 2, "{slide}");
    assert!(math_text(&math[0]).contains("дм"), "{}", math[0]);
    let left = support::shape_with(&slide, "(3)");
    assert!(left.contains(r#"algn="l""#), "{left}");
}

/// The Math issues of `deck`'s report.
fn math_issues(deck: &Deck) -> Vec<String> {
    deck.report
        .issues
        .iter()
        .filter(|i| i.kind == IssueKind::Math)
        .map(|i| i.message.clone())
        .collect()
}

#[test]
fn an_equation_a_show_rule_changes_stays_as_typst_drew_it() {
    // A show rule that changes what an equation draws: Office Math built
    // from its content would show something else, so a display equation
    // is a picture of it, as typst drew it.
    for rule in [
        "#show math.frac: it => [replaced]\n$ a/b + c $",
        "#show math.frac: it => $(it.num) \\/ (it.denom)$\n$ a/b + c $",
        "#show \"x\": \"y\"\n$ x + 1 $",
        "#show regex(\"[a-c]\"): \"z\"\n$ a + b $",
        "#show sym.plus: sym.minus\n$ a + b $",
        "#show math.root: it => [R]\n$ sqrt(x) + 1 $",
        "#show math.attach: it => it.base\n$ x^2 + 1 $",
        "#show math.equation: it => [EQ]\n$ a + b $",
        "#show math.equation: it => it + [tail]\n$ a + b $",
        "#show math.equation: math.bold\n$ a + b $",
    ] {
        let deck = self::deck(rule);
        let slide = deck.slide(1);
        assert!(equations(&slide).is_empty(), "{rule}: {slide}");
        assert_eq!(elements(&slide, "p:pic").len(), 1, "{rule}: {slide}");
        let issues = math_issues(&deck);
        assert!(
            issues
                .iter()
                .any(|i| i.contains("picture") && i.contains("would read")),
            "{rule}: {issues:?}"
        );
    }

    // In a line: its glyphs, as typst drew them.
    let deck = self::deck(
        "#show math.frac: it => [replaced]\nInline $a/b + c$ here.\n\n\
         #show math.equation: it => it + [tail]\nAnd $d + e$ too.",
    );
    let slide = deck.slide(1);
    assert!(equations(&slide).is_empty(), "{slide}");
    let text = texts(&slide);
    assert!(text.contains("replaced") && !text.contains('𝑎'), "{text}");
    assert!(text.contains("tail") && text.contains('𝑑'), "{text}");
    let issues = math_issues(&deck);
    assert_eq!(issues.len(), 2, "{issues:?}");
    assert!(issues.iter().all(|i| i.contains("glyphs")), "{issues:?}");

    // Part of it in another colour: Office Math sets an equation in one.
    let deck = self::deck("#show math.frac: set text(fill: red)\n$ a/b + c $");
    let slide = deck.slide(1);
    assert!(equations(&slide).is_empty(), "{slide}");
    assert_eq!(elements(&slide, "p:pic").len(), 1, "{slide}");
    let issues = math_issues(&deck);
    assert!(issues.iter().any(|i| i.contains("colour")), "{issues:?}");
}

#[test]
fn equations_typst_draws_as_their_content_reads_stay_math() {
    // What typst draws for these is what their content reads: each is
    // Office Math, without an issue.
    let source = "$ x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a) $\n\
        $ sqrt(x) + root(3, y) $\n\
        $ sum_(i=1)^n x_i = integral_0^1 f(x) dif x $\n\
        $ lim_(x -> 0) x = 0 $\n\
        $ mat(1, 2; 3, 4) + vec(a, b) + cases(1 & x > 0, 0) $\n\
        $ hat(beta) + tilde(a) + overbrace(a + b, n) + cancel(z) $\n\
        $ f'(x) + g''(x) $\n\
        $ lr(( a/b ]) + abs(x) + norm(v) + floor(x) $\n\
        $ \"if\" x > 0 \"then\" y $\n\
        $ upright(A) + cal(C) + bold(v) + bb(R) $\n\
        $ binom(n, k) + op(\"sinc\")(x) + sin x $\n\
        $ a \\/ b + x^(1/2) + attach(Q, tl: 1, br: 2) $\n\
        #set math.equation(numbering: \"(1)\")\n\
        $ E = m c^2 $\n\
        $ a &= b + c \\\n &= d $\n";
    let deck = self::deck(source);
    let found: usize = (1..=deck.slide_count())
        .map(|n| equations(&deck.slide(n)).len())
        .sum();
    assert_eq!(found, 14);
    assert!(math_issues(&deck).is_empty(), "{:?}", math_issues(&deck));

    // Show rules that style or wrap an equation, or step a counter beside
    // it, leave what it draws as it reads.
    let deck = self::deck(
        "#show math.equation: set text(fill: blue)\n$ a/b + c $\n\
         #show math.equation: set text(font: \"New Computer Modern Math\")\n\
         #show math.equation: it => { it; counter(\"eq\").step() }\n\
         Inline $x^2$ here.\n\
         #show math.equation: it => box(inset: 2pt, it)\n$ sqrt(2) $",
    );
    assert_eq!(equations(&deck.slide(1)).len(), 3, "{}", deck.slide(1));
    assert!(math_issues(&deck).is_empty(), "{:?}", math_issues(&deck));
}

#[test]
fn set_rules_on_an_equation_s_elements_keep_it_as_typst_drew_it() {
    // Office Math is built from the content, which doesn't hold set rules
    // from outside the equation: where they change what typst draws (its
    // delimiters, its fractions), the equation is a picture of it.
    for source in [
        "#set math.mat(delim: \"[\")\n$ mat(1, 2; 3, 4) $",
        "#set math.mat(delim: none)\n$ mat(1, 2; 3, 4) $",
        "#set math.vec(delim: \"[\")\n$ vec(a, b) $",
        "#set math.cases(delim: \"[\")\n$ cases(1, 0) $",
        "#set math.cases(reverse: true)\n$ cases(1, 0) $",
        "#set math.frac(style: \"horizontal\")\n$ a/b + 1 $",
        "#set math.frac(style: \"skewed\")\n$ a/b + 1 $",
    ] {
        let deck = self::deck(source);
        let slide = deck.slide(1);
        assert!(equations(&slide).is_empty(), "{source}: {slide}");
        assert_eq!(elements(&slide, "p:pic").len(), 1, "{source}: {slide}");
        let issues = math_issues(&deck);
        assert!(
            issues
                .iter()
                .any(|i| i.contains("picture") && i.contains("would read")),
            "{source}: {issues:?}"
        );
    }
    // In a line: its glyphs.
    let deck = self::deck("#set math.frac(style: \"skewed\")\nInline $a/b$ here.");
    let slide = deck.slide(1);
    assert!(equations(&slide).is_empty(), "{slide}");
    assert!(texts(&slide).contains('𝑎'), "{slide}");
    // A skewed fraction its content asks for is math, its slash the one
    // typst draws.
    let deck = self::deck("$ frac(a, b, style: \"skewed\") $");
    let math = equation(&deck);
    assert!(math.contains("<m:type m:val=\"skw\"/>"), "{math}");
    assert!(math_issues(&deck).is_empty(), "{:?}", math_issues(&deck));
}

#[test]
fn equations_typst_draws_otherwise_but_alike_stay_math() {
    // A dotless letter, which typst draws as its letter's dotless form.
    let deck = self::deck(
        "$ dotless.i + 1 $\n$ ı + dotless.j $\n\
         $ bold(dotless.i) + upright(dotless.j) + bold(upright(dotless.i)) $",
    );
    assert_eq!(equations(&deck.slide(1)).len(), 3, "{}", deck.slide(1));
    assert!(math_issues(&deck).is_empty(), "{:?}", math_issues(&deck));

    // A number typst sets against its equation in a narrow column: the
    // equation is math, the number text beside it.
    let source = "#set page(width: 60pt, height: 200pt)\n\
                  #set math.equation(numbering: \"(1)\")\n$ a + b $";
    let pptx = export(&compile_str(source));
    package::assert_valid(&pptx.bytes, source);
    let deck = Deck::new(pptx);
    let math = equation(&deck);
    assert_eq!(math_text(&math), "𝑎+𝑏");
    let number = support::shape_with(&deck.slide(1), "(1)");
    assert!(!number.contains("<a14:m"), "{number}");
    assert!(math_issues(&deck).is_empty(), "{:?}", math_issues(&deck));

    // Across column widths where typst sets the number closer and closer
    // to the equation.
    for eq in ["a + b = c", "f(x) = 0", "a+b+c+d+e+f = g"] {
        for width in (100..=360).step_by(8) {
            let source = format!(
                "#set page(width: {width}pt, height: 540pt, margin: 10pt)\n\
                 #set text(size: 24pt)\n\
                 #set math.equation(numbering: \"(1)\")\n$ {eq} $"
            );
            let deck = Deck::new(export(&compile_str(&source)));
            let slide = deck.slide(1);
            assert_eq!(equations(&slide).len(), 1, "{source}: {slide}");
            assert_eq!(texts(&slide), "(1)", "{source}: {slide}");
            assert!(math_issues(&deck).is_empty(), "{source}: {:?}", math_issues(&deck));
        }
    }
}

#[test]
fn an_equation_typst_breaks_across_pages_shows_each_page_s_rows() {
    // Each slide shows the rows typst set on its page, as typst drew them:
    // a picture of them, not math with every row, nor its rows again as
    // text.
    let source = "#set page(width: 300pt, height: 120pt)\n\
                  #show math.equation: set block(breakable: true)\n\
                  #v(50pt)\n$ a &= b \\ c &= d \\ e &= f \\ g &= h \\ i &= j \\ k &= l $\n\
                  After.";
    let pptx = export(&compile_str(source));
    package::assert_valid(&pptx.bytes, source);
    let deck = Deck::new(pptx);
    assert!(deck.slide_count() >= 2);
    for n in 1..=deck.slide_count() {
        let slide = deck.slide(n);
        assert!(equations(&slide).is_empty(), "{n}: {slide}");
        assert_eq!(elements(&slide, "p:pic").len(), 1, "{n}: {slide}");
        let text = texts(&slide);
        assert!(!text.contains('𝑎') && !text.contains('𝑘'), "{n}: {text}");
    }
    assert!(texts(&deck.slide(deck.slide_count())).contains("After."));
    // Each picture says what it shows, row by row.
    let pic = &elements(&deck.slide(1), "p:pic")[0];
    assert!(pic.contains(r#"descr="𝑎=𝑏 𝑐=𝑑"#), "{pic}");
    let issues = math_issues(&deck);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(issues[0].contains("breaks across"), "{issues:?}");

    // A link in it: a clear shape over it on the page it is on.
    let source = "#set page(width: 300pt, height: 120pt)\n\
                  #show math.equation: set block(breakable: true)\n\
                  #v(50pt)\n$ a \\ b \\ c \\ d \\ #link(\"https://example.com\")[$e$] \\ f $";
    let deck = Deck::new(export(&compile_str(source)));
    let pages: Vec<usize> = (1..=deck.slide_count())
        .filter(|&n| !link_shapes(&deck, n).is_empty())
        .collect();
    assert_eq!(pages, [deck.slide_count()], "{:?}", deck.report.issues);
}

#[test]
fn a_fraction_in_a_line_takes_the_text_s_size() {
    // A fraction whose parts typst sets as scripts is math at the text's
    // size, which PowerPoint scales its parts down from, with text before
    // it or not.
    for body in [
        "$1/2$ of the total",
        "- $1/2$ of the total",
        "#table(columns: 2, [$1/2$], [x])",
        "$1/2$",
        "Half: $1/2$ of it",
        "$ 1/2 $",
        "$x^2$ here",
        "$sum_i x$ here",
        "$display(1/2)$ here",
        "$(1/2)/(3/4)$ of the total",
        "- $(1/2)/(3/4)$ of the total",
        "#table(columns: 2, [$(a/b)/(c/d)$], [x])",
        "$1/(1/2)$ of the total",
    ] {
        let deck = self::deck(body);
        let math = equation(&deck);
        let runs = elements(&math, "m:r");
        assert!(!runs.is_empty(), "{body}: {math}");
        for run in runs {
            assert!(run.contains(r#"sz="2400""#), "{body}: {run}");
        }
    }
    // In a font without a math table, which typst scales scripts in as
    // it does by default.
    for body in [
        "$1/2$",
        "- $1/2$ of the total",
        "#table(columns: 2, [$1/2$], [x])",
        "$1/2$ #text(size: 12pt)[small after]",
        "$(1/2)/(3/4)$",
        "- $(1/2)/(3/4)$ of the total",
    ] {
        let source =
            format!("#show math.equation: set text(font: \"Libertinus Serif\")\n{body}");
        let deck = self::deck(&source);
        for run in elements(&equation(&deck), "m:r") {
            assert!(run.contains(r#"sz="2400""#), "{body}: {run}");
        }
    }
    // Set in its equation's own size.
    let deck =
        self::deck("#show math.equation: set text(size: 20pt)\n$1/2$ of the total");
    for run in elements(&equation(&deck), "m:r") {
        assert!(run.contains(r#"sz="2000""#), "{run}");
    }
}

/// The text of each math run (`m:t`) in `xml`, and whether it is normal
/// text (`m:nor`).
fn math_runs(xml: &str) -> Vec<(String, bool)> {
    elements(xml, "m:r")
        .iter()
        .map(|run| (math_text(run), run.contains("<m:nor/>")))
        .collect()
}

#[test]
fn operators_beside_text_or_at_a_start_keep_typst_s_spaces() {
    // An operator beside quoted text (a unit) is normal text with the
    // spaces typst puts around it: medium ones around a binary operator,
    // thick ones around a relation. A relation at the start of the
    // equation is spaced on its right only, as typst spaces it.
    let deck = deck("Water $= 18 \"g\" times 16 = 288 \"g\"$ here.");
    let runs = math_runs(&equation(&deck));
    assert_eq!(
        runs,
        [
            ("=\u{2005}".to_string(), true),
            ("18".into(), false),
            (" g".into(), true),
            ("\u{205F}×\u{205F}".into(), true),
            ("16".into(), false),
            ("=".into(), false),
            ("288".into(), false),
            (" g".into(), true),
        ]
    );
    // Readers without Office Math read the spaces too.
    let slide = deck.slide(1);
    assert!(texts(&slide).contains("= 18 g × 16 = 288 g"), "{slide}");

    // Between words, and a relation after another or in a row's alignment
    // point: spaced as typst spaces it.
    let math = equation(&self::deck(
        "$ \"posterior odds\" = \"likelihood ratio\" times \"prior odds\" $",
    ));
    let runs = math_runs(&math);
    assert_eq!(runs[1], ("\u{2005}=\u{2005}".to_string(), true), "{math}");
    assert_eq!(runs[3], ("\u{205F}×\u{205F}".to_string(), true), "{math}");
    let math = equation(&self::deck("$ a &= b \\ &= c + \"d\" $"));
    let runs = math_runs(&math);
    let equals: Vec<_> = runs.iter().filter(|(t, _)| t.contains('=')).collect();
    assert_eq!(equals, [&("=".to_string(), false), &("=".to_string(), false)], "{math}");
    assert!(runs.contains(&("\u{205F}+\u{205F}".to_string(), true)), "{math}");

    // Before a sign, a large operator or `±`, typst spaces the operator
    // on its right too. A sign after an operator set as normal text is
    // normal text, without spaces.
    for (body, op, sign) in [
        ("$\"profit\" = -3$", "\u{2005}=\u{2005}", "−"),
        ("$18 \"g\" = -x$", "\u{2005}=\u{2005}", "−"),
        ("$\"a\" times -\"b\"$", "\u{205F}×\u{205F}", "−"),
        ("$\"a\" = plus.minus 1$", "\u{2005}=\u{2005}", "±"),
        ("$= -3$", "=\u{2005}", "−"),
    ] {
        let math = equation(&self::deck(body));
        let runs = math_runs(&math);
        let at = runs.iter().position(|(t, _)| t == op);
        let at = at.unwrap_or_else(|| panic!("{body}: {runs:?}"));
        assert_eq!(runs[at + 1], (sign.to_string(), true), "{body}: {runs:?}");
    }
    let deck = self::deck("$\"profit\" = -3$");
    let slide = deck.slide(1);
    assert!(texts(&slide).contains("profit = −3"), "{slide}");
    let runs = math_runs(&equation(&self::deck("$\"a\" = sum x$")));
    assert!(runs.contains(&("\u{2005}=\u{2005}".to_string(), true)), "{runs:?}");
    let math = equation(&self::deck("$ \"net\" &= -\"cost\" + \"gain\" $"));
    let runs = math_runs(&math);
    assert!(runs.contains(&("\u{2005}=\u{2005}".to_string(), true)), "{math}");
    assert!(runs.contains(&("\u{205F}+\u{205F}".to_string(), true)), "{math}");
    // Not beside punctuation, nor between relations or before a closing
    // delimiter.
    let runs = math_runs(&equation(&self::deck("$\"a\" =, b$")));
    assert!(runs.contains(&("\u{2005}=".to_string(), true)), "{runs:?}");
    let runs = math_runs(&equation(&self::deck("$\"a\" = < b$")));
    assert!(runs.contains(&("\u{2005}=".to_string(), true)), "{runs:?}");
    let runs = math_runs(&equation(&self::deck("$(\"a\" +)$")));
    assert!(runs.contains(&("\u{205F}+".to_string(), true)), "{runs:?}");

    // Between operands, and a sign: `PowerPoint` spaces them as typst
    // does, so they stay math.
    for body in ["$3 times 4 = 12$", "$-x + y$", "$a <= b$", "$f(x) = -1$"] {
        let math = equation(&self::deck(body));
        assert!(!math.contains("<m:nor/>"), "{body}: {math}");
    }
}

#[test]
fn operators_beside_text_in_fractions_roots_and_matrices_keep_typst_s_spaces() {
    // In a display fraction's parts, a root and a display matrix's cells,
    // typst sets text at text size or larger and spaces an operator beside
    // quoted text: so does the deck.
    let spaced = "\u{205F}×\u{205F}";
    for body in [
        "$ (\"a\" times \"b\") / 2 $",
        "$ 1 / (\"a\" times \"b\") $",
        "$ sqrt(\"a\" times \"b\") $",
        "See $sqrt(\"a\" times \"b\")$ here.",
        "$ root(3, \"a\" times \"b\") $",
        "$ mat(\"a\" times \"b\", 1; 2, 3) $",
        "See $(\"a\" times \"b\") slash 2$ here.",
    ] {
        let math = equation(&deck(body));
        let runs = math_runs(&math);
        assert!(runs.contains(&(spaced.to_string(), true)), "{body}: {runs:?}");
    }
    // In a fraction's parts or a matrix's cells in a line, a script, or a
    // fraction in a display fraction's parts, typst sets text at script
    // size and doesn't space it: nor does the deck.
    for body in [
        "See $(\"a\" times \"b\")/2$ here.",
        "See $mat(\"a\" times \"b\", 1)$ here.",
        "$ x^(\"a\" times \"b\") $",
        "$ ((\"a\" times \"b\") / 2) / 3 $",
        "$ root(\"a\" times \"b\", 2) $",
    ] {
        let math = equation(&deck(body));
        let runs = math_runs(&math);
        assert!(!runs.iter().any(|(t, _)| t.contains('\u{205F}')), "{body}: {runs:?}");
        assert!(runs.contains(&("×".to_string(), false)), "{body}: {runs:?}");
    }
}
