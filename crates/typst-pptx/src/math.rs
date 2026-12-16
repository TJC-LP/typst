//! An equation as `PowerPoint` math: Office Math (OMML) built from the
//! equation's content, the way `PowerPoint` stores a slide's equations
//! (an `a14:m` in the paragraph, see [`crate::output::ooxml::lower`]).
//!
//! The content tree says what typst laid out: fractions, scripts and
//! limits, roots, accents, delimiters, matrices, vectors and cases, text
//! and operators. Letters take the same styled characters typst draws
//! (math italic for a variable, upright for text and operator names), so
//! `PowerPoint` shows them as typst does. Content OMML has no place for (a
//! box, an image, a set rule's show rule), or text styled apart from the
//! rest (another colour, size or font), makes [`convert`] fail with why:
//! the equation then stays as typst drew it.
//!
//! Each run (`m:r`) carries an empty `a:rPr`, which the writer fills with
//! the run's size and colour.

use codex::styling::{MathStyle, to_style};
use typst::foundations::{
    Content, Packed, SequenceElem, StyleChain, StyledElem, Styles, SymbolElem,
};
use typst::layout::{HElem, Spacing};
use typst::math::{
    AccentElem, AlignPointElem, AttachElem, BinomElem, CancelElem, CasesElem, ClassElem,
    EquationElem, FracElem, FracStyle, Limits, LimitsElem, LrElem, MatElem, MidElem,
    OpElem, OverbraceElem, OverbracketElem, OverlineElem, OverparenElem, OvershellElem,
    PrimesElem, RootElem, ScriptsElem, StretchElem, UnderbraceElem, UnderbracketElem,
    UnderlineElem, UnderparenElem, UndershellElem, VecElem,
};
use typst::model::LinkElem;
use typst::text::{LinebreakElem, SpaceElem, TextElem};
use typst::utils::default_math_class;
use unicode_math_class::MathClass;

use crate::output::ooxml::{Element, serialize_fragment};

/// An equation as OMML.
#[derive(Debug, Clone, PartialEq)]
pub struct Omml {
    /// The `m:oMath` element, its prefix undeclared.
    pub xml: String,
    /// The equation in a linear form, for a reader without OMML: the
    /// characters typst draws, with `/` and `√` where typst stacks or roots
    /// them, in pieces raised or lowered where typst sets scripts.
    pub pieces: Vec<(String, Option<Shift>)>,
    /// Whether some of it sits on the baseline at the equation's own size:
    /// not all of it is a fraction, whose parts are smaller in a line.
    pub on_baseline: bool,
    /// Whether a line break splits it into rows.
    pub breaks: bool,
    /// Whether all of it is fractions stacked in a line, whose parts typst
    /// sets smaller than the equation (as scripts).
    pub stacked: bool,
    /// For stacked fractions: how many sizes smaller than the equation
    /// typst sets its largest text, one for a fraction's parts (scripts),
    /// two for a fraction's in a fraction's (scripts of scripts).
    pub depth: usize,
    /// The characters `PowerPoint` draws for it, in its order: its text,
    /// delimiters, operators and accents, without what it draws as lines
    /// (a fraction's bar, a radical's overline).
    pub drawn: String,
}

impl Omml {
    /// The linear form's text.
    pub fn text(&self) -> String {
        self.pieces.iter().map(|(text, _)| text.as_str()).collect()
    }
}

/// The equation's content as OMML, or why it can't be.
pub fn convert(equation: &Packed<EquationElem>) -> Result<Omml, String> {
    // The equation's realized fields are on the element (typst
    // materializes them), so they read the same with any chain; the math
    // styles (`bold`, `upright`, ...) come from the body's own styles. Set
    // rules outside it on its elements (a matrix's delimiters, ...) are
    // not here: where they change what typst draws, the equation stays as
    // typst drew it (see `crate::walk`).
    let empty = Styles::new();
    let styles = StyleChain::new(&empty);
    let block = equation.block.get(styles);
    let rows = Reader { display: block }.rows(&equation.body, styles)?;
    let breaks = matches!(rows, Rows::Many(_));
    let nodes = match rows {
        Rows::One(nodes) => unaligned(nodes),
        Rows::Many(rows) => vec![Node::EqArr(rows)],
    };
    let nodes = spaced_operators(nodes, block);
    let mut math = Element::new(Some("m"), "oMath");
    for node in &nodes {
        math = math.with_child(node.omml());
    }
    let mut linear = Linear::default();
    linear.nodes(&nodes);
    let on_baseline = nodes
        .iter()
        .any(|node| !matches!(node, Node::Frac { .. } | Node::Align));
    let stacked = nodes.iter().any(|node| matches!(node, Node::Frac { .. }))
        && nodes
            .iter()
            .all(|node| matches!(node, Node::Frac { small: true, .. } | Node::Align));
    let depth = if stacked { shallowest(&nodes).unwrap_or(0).min(2) } else { 0 };
    let mut drawn = String::new();
    for node in &nodes {
        node.drawn(&mut drawn);
    }
    Ok(Omml {
        xml: serialize_fragment(&math),
        pieces: linear.pieces,
        on_baseline,
        breaks,
        stacked,
        depth,
        drawn,
    })
}

/// Fails when `styles` set how some of an equation's text looks (its
/// colour, size, font, weight, ...): its runs of Office Math all take the
/// equation's one look, so the equation stays as typst drew it.
fn local_text_style(styles: &Styles) -> Result<(), String> {
    let local = StyleChain::new(styles);
    let set = [
        (local.has(TextElem::fill), "colour"),
        (local.has(TextElem::size), "size"),
        (local.has(TextElem::font), "font"),
        (local.has(TextElem::weight) || local.has(TextElem::delta), "weight"),
        (local.has(TextElem::style) || local.has(TextElem::emph), "style"),
        (local.has(TextElem::stretch), "width"),
        (local.has(TextElem::stroke), "stroke"),
        (local.has(TextElem::tracking) || local.has(TextElem::spacing), "spacing"),
        (local.has(TextElem::baseline), "baseline"),
        (local.has(TextElem::deco), "decoration"),
        (local.has(TextElem::case) || local.has(TextElem::smallcaps), "case"),
    ];
    match set.iter().find(|(has, _)| *has) {
        Some((_, what)) => Err(format!(
            "it sets the {what} of some of its text, which PowerPoint math sets as \
             the equation's"
        )),
        None => Ok(()),
    }
}

/// One part of an equation, as OMML has it.
#[derive(Debug, Clone)]
enum Node {
    /// Text: `plain` keeps its letters upright (`m:sty="p"`); `spaced`:
    /// quoted text, which keeps the spaces around it.
    Run { text: String, plain: bool, spaced: bool },
    /// An operator set as normal text, with the spaces typst puts on its
    /// `left` and `right` (thick ones around a relation, else medium), where
    /// `PowerPoint` may set it tighter: beside quoted text, or a relation at
    /// the start of a row, and a sign after such an operator (see
    /// [`spaced_operators`]).
    Op { text: String, left: bool, right: bool, thick: bool },
    /// A space in the source, until the row settles whether it shows.
    Space,
    /// A fraction: `kind` is OMML's `bar`, `skw`, `lin` or `noBar`;
    /// `small`: stacked in a line, its parts set as scripts.
    Frac { num: Vec<Node>, den: Vec<Node>, kind: &'static str, small: bool },
    /// A base with scripts on its right.
    Scripts { base: Vec<Node>, sub: Option<Vec<Node>>, sup: Option<Vec<Node>> },
    /// A base with scripts on its left.
    Pre { base: Vec<Node>, sub: Vec<Node>, sup: Vec<Node> },
    /// A base with limits below and above.
    Limits { base: Vec<Node>, below: Option<Vec<Node>>, above: Option<Vec<Node>> },
    /// A large operator over what follows it, its limits below and above
    /// (`under`) or as scripts.
    Nary {
        chr: String,
        sub: Option<Vec<Node>>,
        sup: Option<Vec<Node>>,
        under: bool,
        body: Vec<Node>,
    },
    /// A root, with its index if it has one.
    Rad { degree: Option<Vec<Node>>, body: Vec<Node> },
    /// An accent over (or under) a base.
    Acc { chr: char, base: Vec<Node> },
    /// A line over or under a base.
    Bar { top: bool, base: Vec<Node> },
    /// A brace, bracket or parenthesis over or under a base.
    GroupChr { chr: char, top: bool, base: Vec<Node> },
    /// Delimiters around their content; an empty string is no delimiter.
    Delim { open: String, close: String, body: Vec<Node> },
    /// A matrix's rows of cells.
    Matrix(Vec<Vec<Vec<Node>>>),
    /// Rows set one below the other, aligned at their `&`.
    EqArr(Vec<Vec<Node>>),
    /// Struck-through content (`cancel`): down, up, or both.
    Cancel { down: bool, up: bool, base: Vec<Node> },
    /// An alignment point, in rows that align (`&`).
    Align,
}

/// What a piece of content reads as: one row, or rows a line break split
/// it into.
enum Rows {
    One(Vec<Node>),
    Many(Vec<Vec<Node>>),
}

/// Reads content into [`Node`]s. `display`: whether the content is set in
/// display style, where a large operator's limits go below and above.
#[derive(Clone, Copy)]
struct Reader {
    display: bool,
}

impl Reader {
    /// Content that a line break may split into rows.
    fn rows(self, content: &Content, styles: StyleChain) -> Result<Rows, String> {
        let mut rows = vec![vec![]];
        self.push(content, styles, &mut rows)?;
        let rows: Vec<Vec<Node>> =
            rows.into_iter().map(|row| self.group_operands(spaces(row))).collect();
        Ok(if rows.len() == 1 {
            Rows::One(rows.into_iter().next().unwrap_or_default())
        } else {
            Rows::Many(rows)
        })
    }

    /// Content as one row: a line break in it is an error, and an
    /// alignment point aligns nothing.
    fn row(self, content: &Content, styles: StyleChain) -> Result<Vec<Node>, String> {
        self.aligned_row(content, styles).map(unaligned)
    }

    /// Content as one row of rows that align (a case).
    fn aligned_row(
        self,
        content: &Content,
        styles: StyleChain,
    ) -> Result<Vec<Node>, String> {
        match self.rows(content, styles)? {
            Rows::One(nodes) => Ok(nodes),
            Rows::Many(_) => Err("it breaks a line inside a part".into()),
        }
    }

    /// Content in a smaller style (a script, a fraction's parts): no limits
    /// for large operators.
    fn inner(self) -> Self {
        Self { display: false }
    }

    /// Reads `content` onto the last of `rows`; a line break starts another.
    fn push(
        self,
        content: &Content,
        styles: StyleChain,
        rows: &mut Vec<Vec<Node>>,
    ) -> Result<(), String> {
        if let Some(sequence) = content.to_packed::<SequenceElem>() {
            for child in &sequence.children {
                self.push(child, styles, rows)?;
            }
            return Ok(());
        }
        if let Some(styled) = content.to_packed::<StyledElem>() {
            local_text_style(&styled.styles)?;
            let styles = styles.chain(&styled.styles);
            let local = StyleChain::new(&styled.styles);
            let reader = if local.has(EquationElem::size) {
                Self {
                    display: matches!(
                        local.get(EquationElem::size),
                        typst::math::MathSize::Display
                    ),
                }
            } else {
                self
            };
            return reader.push(&styled.child, styles, rows);
        }
        if content.is::<LinebreakElem>() {
            rows.push(vec![]);
            return Ok(());
        }
        let row = rows.last_mut().expect("there is a row");
        if content.is::<AlignPointElem>() {
            row.push(Node::Align);
            return Ok(());
        }
        row.extend(self.node(content, styles)?);
        Ok(())
    }

    /// One element's nodes.
    fn node(self, content: &Content, styles: StyleChain) -> Result<Vec<Node>, String> {
        if let Some(symbol) = content.to_packed::<SymbolElem>() {
            let italic = styles.get(EquationElem::italic);
            return Ok(vec![run(&symbol.text, styles, italic)]);
        }
        if let Some(text) = content.to_packed::<TextElem>() {
            // typst sets text upright unless told otherwise.
            let italic = styles.get(EquationElem::italic).or(Some(false));
            let one_line: String =
                text.text.chars().map(|c| if c == '\n' { ' ' } else { c }).collect();
            let mut node = run(one_line.trim_end(), styles, italic);
            if let Node::Run { spaced, .. } = &mut node {
                // A number is not text that keeps its spaces.
                *spaced = !text.text.chars().all(|c| c.is_ascii_digit() || c == '.');
            }
            return Ok(vec![node]);
        }
        if content.is::<SpaceElem>() {
            // Kept only beside quoted text (see `spaces`): `PowerPoint`
            // spaces math by its operators, as typst does.
            return Ok(vec![Node::Space]);
        }
        if let Some(h) = content.to_packed::<HElem>() {
            return Ok(spacing(&h.amount).into_iter().collect());
        }
        if content.is::<AlignPointElem>() {
            return Ok(vec![Node::Align]);
        }
        if let Some(equation) = content.to_packed::<EquationElem>() {
            return self.row(&equation.body, styles);
        }
        if let Some(styled) = content.to_packed::<StyledElem>() {
            local_text_style(&styled.styles)?;
            let styles = styles.chain(&styled.styles);
            return self.row(&styled.child, styles);
        }
        if content.is::<SequenceElem>() {
            return self.row(content, styles);
        }
        if let Some(frac) = content.to_packed::<FracElem>() {
            let inner = self.inner();
            let mut num = inner.row(&frac.num, styles)?;
            let mut den = inner.row(&frac.denom, styles)?;
            let kind = match frac.style.get(styles) {
                FracStyle::Vertical => "bar",
                FracStyle::Skewed => "skw",
                FracStyle::Horizontal => {
                    // typst keeps the parentheses a slash took off.
                    if frac.num_deparenthesized.get(styles) {
                        num = vec![paren(num)];
                    }
                    if frac.denom_deparenthesized.get(styles) {
                        den = vec![paren(den)];
                    }
                    "lin"
                }
            };
            let small = !self.display && kind == "bar";
            return Ok(vec![Node::Frac { num, den, kind, small }]);
        }
        if let Some(binom) = content.to_packed::<BinomElem>() {
            let inner = self.inner();
            let num = inner.row(&binom.upper, styles)?;
            let mut den = vec![];
            for (i, lower) in binom.lower.iter().enumerate() {
                if i > 0 {
                    den.push(Node::Run { text: ",".into(), plain: false, spaced: false });
                }
                den.extend(inner.row(lower, styles)?);
            }
            return Ok(vec![paren(vec![Node::Frac {
                num,
                den,
                kind: "noBar",
                small: false,
            }])]);
        }
        if let Some(attach) = content.to_packed::<AttachElem>() {
            return self.attach(attach, styles);
        }
        if let Some(primes) = content.to_packed::<PrimesElem>() {
            return Ok(vec![Node::Run {
                text: primes_text(primes.count),
                plain: false,
                spaced: false,
            }]);
        }
        if let Some(scripts) = content.to_packed::<ScriptsElem>() {
            return self.row(&scripts.body, styles);
        }
        if let Some(limits) = content.to_packed::<LimitsElem>() {
            return self.row(&limits.body, styles);
        }
        if let Some(stretch) = content.to_packed::<StretchElem>() {
            return self.row(&stretch.body, styles);
        }
        if let Some(class) = content.to_packed::<ClassElem>() {
            return self.row(&class.body, styles);
        }
        if let Some(mid) = content.to_packed::<MidElem>() {
            return self.row(&mid.body, styles);
        }
        // A link is what it links: the deck keeps the link apart from the
        // math (see `crate::walk`).
        if let Some(link) = content.to_packed::<LinkElem>() {
            return self.row(&link.body, styles);
        }
        if let Some(root) = content.to_packed::<RootElem>() {
            let degree = match root.index.get_ref(styles) {
                Some(index) => Some(self.inner().row(index, styles)?),
                None => None,
            };
            let body = self.row(&root.radicand, styles)?;
            return Ok(vec![Node::Rad { degree, body }]);
        }
        if let Some(accent) = content.to_packed::<AccentElem>() {
            let base = self.row(&accent.base, styles)?;
            let chr = accent.accent.0;
            return Ok(vec![if accent.accent.is_bottom() {
                Node::GroupChr { chr, top: false, base }
            } else {
                Node::Acc { chr, base }
            }]);
        }
        if let Some(lr) = content.to_packed::<LrElem>() {
            return self.lr(lr, styles);
        }
        if let Some(op) = content.to_packed::<OpElem>() {
            // An operator's name is upright text.
            let mut nodes = self.row(&op.text, styles)?;
            for node in &mut nodes {
                if let Node::Run { plain, .. } = node {
                    *plain = true;
                }
            }
            return Ok(nodes);
        }
        if let Some(mat) = content.to_packed::<MatElem>() {
            if mat.augment.get_cloned(styles).is_some() {
                return Err("a matrix has augmentation lines".into());
            }
            let inner = self.inner();
            let mut rows = vec![];
            for row in &mat.rows {
                let cells = row
                    .iter()
                    .map(|cell| inner.row(cell, styles))
                    .collect::<Result<Vec<_>, _>>()?;
                rows.push(cells);
            }
            return Ok(delimited(mat.delim.get(styles), vec![Node::Matrix(rows)]));
        }
        if let Some(vec) = content.to_packed::<VecElem>() {
            let inner = self.inner();
            let rows = vec
                .children
                .iter()
                .map(|cell| inner.row(cell, styles).map(|cell| vec![cell]))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(delimited(vec.delim.get(styles), vec![Node::Matrix(rows)]));
        }
        if let Some(cases) = content.to_packed::<CasesElem>() {
            let inner = self.inner();
            let rows = cases
                .children
                .iter()
                .map(|row| inner.aligned_row(row, styles))
                .collect::<Result<Vec<_>, _>>()?;
            let delim = cases.delim.get(styles);
            let (open, close) = if cases.reverse.get(styles) {
                (None, delim.close())
            } else {
                (delim.open(), None)
            };
            return Ok(vec![Node::Delim {
                open: open.map(String::from).unwrap_or_default(),
                close: close.map(String::from).unwrap_or_default(),
                body: vec![Node::EqArr(rows)],
            }]);
        }
        if let Some(line) = content.to_packed::<OverlineElem>() {
            return Ok(vec![Node::Bar {
                top: true,
                base: self.row(&line.body, styles)?,
            }]);
        }
        if let Some(line) = content.to_packed::<UnderlineElem>() {
            return Ok(vec![Node::Bar {
                top: false,
                base: self.row(&line.body, styles)?,
            }]);
        }
        macro_rules! group {
            ($elem:ty, $chr:expr, $top:expr) => {
                if let Some(elem) = content.to_packed::<$elem>() {
                    let base = self.row(&elem.body, styles)?;
                    let group = vec![Node::GroupChr { chr: $chr, top: $top, base }];
                    let Some(note) = elem.annotation.get_ref(styles) else {
                        return Ok(group);
                    };
                    let note = Some(self.inner().row(note, styles)?);
                    let (below, above) = if $top { (None, note) } else { (note, None) };
                    return Ok(vec![Node::Limits { base: group, below, above }]);
                }
            };
        }
        group!(UnderbraceElem, '⏟', false);
        group!(OverbraceElem, '⏞', true);
        group!(UnderbracketElem, '⎵', false);
        group!(OverbracketElem, '⎴', true);
        group!(UnderparenElem, '⏝', false);
        group!(OverparenElem, '⏜', true);
        group!(UndershellElem, '⏡', false);
        group!(OvershellElem, '⏠', true);
        if let Some(cancel) = content.to_packed::<CancelElem>() {
            let base = self.row(&cancel.body, styles)?;
            let inverted = cancel.inverted.get(styles);
            let cross = cancel.cross.get(styles);
            return Ok(vec![Node::Cancel {
                down: cross || inverted,
                up: cross || !inverted,
                base,
            }]);
        }
        Err(format!(
            "it holds {}, which PowerPoint math has no place for",
            content.elem().name()
        ))
    }

    /// An attachment: scripts, limits, or a large operator's bounds.
    fn attach(
        self,
        attach: &Packed<AttachElem>,
        styles: StyleChain,
    ) -> Result<Vec<Node>, String> {
        let inner = self.inner();
        let part = |content: Option<Content>| -> Result<Option<Vec<Node>>, String> {
            content.map(|c| inner.row(&c, styles)).transpose()
        };
        let t = part(attach.t.get_cloned(styles))?;
        let b = part(attach.b.get_cloned(styles))?;
        let tl = part(attach.tl.get_cloned(styles))?;
        let bl = part(attach.bl.get_cloned(styles))?;
        let tr = part(attach.tr.get_cloned(styles))?;
        let br = part(attach.br.get_cloned(styles))?;

        // Whether the base takes its attachments below and above, as typst
        // decides: a `limits` or `scripts` around it, an operator's own
        // setting, or its character's default.
        let mut base = &attach.base;
        let mut limits = None;
        loop {
            if let Some(l) = base.to_packed::<LimitsElem>() {
                limits.get_or_insert(l.inline.get(styles) || self.display);
                base = &l.body;
            } else if let Some(s) = base.to_packed::<ScriptsElem>() {
                limits.get_or_insert(false);
                base = &s.body;
            } else if let Some(equation) = base.to_packed::<EquationElem>() {
                base = &equation.body;
            } else {
                break;
            }
        }
        let large = large_operator(base);
        let limits = limits.unwrap_or_else(|| {
            if let Some(op) = base.to_packed::<OpElem>() {
                op.limits.get(styles) && self.display
            } else if let Some(c) = single_char(base) {
                match Limits::for_char(c) {
                    Limits::Always => true,
                    Limits::Display => self.display,
                    Limits::Never => false,
                }
            } else {
                false
            }
        });
        let join = |a: Option<Vec<Node>>, b: Option<Vec<Node>>| match (a, b) {
            (Some(mut a), Some(b)) => {
                a.extend(b);
                Some(a)
            }
            (a, b) => a.or(b),
        };

        let mut nodes = if let Some(chr) = large {
            // A large operator: its limits or scripts are its bounds; what it
            // applies to joins it later (see `group_operands`).
            let (sub, sup) =
                if limits { (b, t) } else { (join(br.clone(), b), join(tr.clone(), t)) };
            let node = Node::Nary { chr, sub, sup, under: limits, body: vec![] };
            if limits && (tr.is_some() || br.is_some()) {
                vec![Node::Scripts { base: vec![node], sub: br, sup: tr }]
            } else {
                vec![node]
            }
        } else {
            let base = self.row(base, styles)?;
            if limits {
                let below_above = Node::Limits { base, below: b, above: t };
                if tr.is_some() || br.is_some() {
                    vec![Node::Scripts { base: vec![below_above], sub: br, sup: tr }]
                } else {
                    vec![below_above]
                }
            } else {
                // A prime and a superscript read as one superscript.
                let sup = join(tr, t);
                let sub = join(br, b);
                if sub.is_none() && sup.is_none() {
                    base
                } else {
                    vec![Node::Scripts { base, sub, sup }]
                }
            }
        };
        if tl.is_some() || bl.is_some() {
            nodes = vec![Node::Pre {
                base: nodes,
                sub: bl.unwrap_or_default(),
                sup: tl.unwrap_or_default(),
            }];
        }
        Ok(nodes)
    }

    /// Delimiters around content, matched (`lr`, or brackets typst paired).
    fn lr(self, lr: &Packed<LrElem>, styles: StyleChain) -> Result<Vec<Node>, String> {
        let mut children: Vec<Content> = vec![];
        flatten(&lr.body, &mut children);
        let fence = |content: Option<&Content>| -> Option<String> {
            let text = symbol_text(content?)?;
            let mut chars = text.chars();
            let c = chars.next()?;
            (chars.next().is_none()
                && matches!(
                    default_math_class(c),
                    Some(MathClass::Opening | MathClass::Closing | MathClass::Fence)
                ))
            .then(|| text.to_string())
        };
        // Spaces at its ends are not between anything.
        while children.first().is_some_and(|c| c.is::<SpaceElem>()) {
            children.remove(0);
        }
        while children.last().is_some_and(|c| c.is::<SpaceElem>()) {
            children.pop();
        }
        let open = fence(children.first());
        let close = if children.len() > 1 { fence(children.last()) } else { None };
        if open.is_none() && close.is_none() {
            return self.row(&lr.body, styles);
        }
        let start = usize::from(open.is_some());
        let end = children.len() - usize::from(close.is_some());
        let mut body = vec![];
        for child in &children[start..end] {
            let mut rows = vec![vec![]];
            self.push(child, styles, &mut rows)?;
            if rows.len() > 1 {
                return Err("it breaks a line inside delimiters".into());
            }
            body.extend(rows.into_iter().flatten());
        }
        Ok(vec![Node::Delim {
            open: open.unwrap_or_default(),
            close: close.unwrap_or_default(),
            body: self.group_operands(spaces(unaligned(body))),
        }])
    }

    /// Gives each large operator what it applies to: what follows it, up to
    /// a relation, an alignment point, punctuation or another large
    /// operator at the same level.
    fn group_operands(self, nodes: Vec<Node>) -> Vec<Node> {
        let mut out: Vec<Node> = vec![];
        let mut open: Option<usize> = None;
        for node in nodes {
            let ends = match &node {
                Node::Align | Node::Nary { .. } => true,
                Node::Run { text, .. } => text.chars().next().is_some_and(|c| {
                    matches!(
                        default_math_class(c),
                        Some(MathClass::Relation | MathClass::Punctuation)
                    )
                }),
                _ => false,
            };
            if ends {
                open = None;
            }
            match (open, &node) {
                (Some(i), _) => {
                    if let Node::Nary { body, .. } = &mut out[i] {
                        body.push(node);
                    }
                }
                (None, Node::Nary { .. }) => {
                    open = Some(out.len());
                    out.push(node);
                }
                (None, _) => out.push(node),
            }
        }
        // An operator with nothing after it is set as its character with
        // its scripts or limits: OMML would show an empty box for its body.
        out.into_iter()
            .map(|node| match node {
                Node::Nary { chr, sub, sup, under, body } if body.is_empty() => {
                    let base = vec![Node::Run { text: chr, plain: false, spaced: false }];
                    if sub.is_none() && sup.is_none() {
                        base.into_iter().next().expect("one run")
                    } else if under {
                        Node::Limits { base, below: sub, above: sup }
                    } else {
                        Node::Scripts { base, sub, sup }
                    }
                }
                node => node,
            })
            .collect()
    }
}

/// A run of styled text: each character as typst draws it in math (a
/// variable in math italic, and so on), upright where typst keeps it so.
fn run(text: &str, styles: StyleChain, italic: Option<bool>) -> Node {
    let variant = styles.get(EquationElem::variant);
    let bold = styles.get(EquationElem::bold);
    let styled: String = text
        .chars()
        .flat_map(|c| to_style(c, MathStyle::select(c, variant, bold, italic)))
        .collect();
    // A letter left as it is stays upright: `PowerPoint` would set a plain
    // letter in italic.
    let plain = styled.chars().any(|c| c.is_alphabetic() && (c as u32) < 0x2000);
    Node::Run { text: styled, plain, spaced: false }
}

/// A row without its alignment points, which align only rows.
fn unaligned(nodes: Vec<Node>) -> Vec<Node> {
    nodes
        .into_iter()
        .filter(|node| !matches!(node, Node::Align))
        .collect()
}

/// Settles a row's spaces as typst does: a space shows only next to quoted
/// text, and not beside an operator, which spaces itself. It joins the
/// text.
fn spaces(nodes: Vec<Node>) -> Vec<Node> {
    let operator = |node: Option<&Node>| match node {
        Some(Node::Run { text, .. }) => single(text).is_some_and(|c| {
            matches!(
                default_math_class(c),
                Some(
                    MathClass::Binary
                        | MathClass::Vary
                        | MathClass::Relation
                        | MathClass::Large
                        | MathClass::Punctuation
                )
            )
        }),
        _ => false,
    };
    let text = |node: Option<&Node>| matches!(node, Some(Node::Run { spaced: true, .. }));
    let mut out: Vec<Node> = vec![];
    let mut space = false;
    for mut node in nodes {
        if matches!(node, Node::Space) {
            space = !out.is_empty();
            continue;
        }
        if std::mem::take(&mut space)
            && (text(out.last()) || text(Some(&node)))
            && !operator(out.last())
            && !operator(Some(&node))
        {
            if let Some(Node::Run { text, spaced: true, .. }) = out.last_mut() {
                text.push(' ');
            } else if let Node::Run { text, .. } = &mut node {
                text.insert(0, ' ');
            }
        }
        out.push(node);
    }
    out
}

/// How many sizes smaller than the row typst sets the largest text in
/// `nodes`: a stacked fraction's parts one smaller, a script one smaller
/// than its base. `None` without text.
fn shallowest(nodes: &[Node]) -> Option<usize> {
    nodes.iter().filter_map(Node::shallowest).min()
}

/// A medium mathematical space: typst's 4/18 em around a binary operator.
const MEDIUM: char = '\u{205F}';
/// A four-per-em space: about typst's 5/18 em around a relation.
const THICK: char = '\u{2005}';

/// The math class of a run that is one operator: a binary operator (or
/// one that may be), or a relation.
fn operator_class(node: &Node) -> Option<MathClass> {
    let Node::Run { text, plain: false, spaced: false } = node else {
        return None;
    };
    let class = default_math_class(single(text)?)?;
    matches!(class, MathClass::Binary | MathClass::Vary | MathClass::Relation)
        .then_some(class)
}

/// Gives an operator the spaces typst puts around it, as normal text,
/// where `PowerPoint` may set it tighter: one beside quoted text (a unit, a
/// word), and a relation at the start of a row, which typst spaces on its
/// right. Elsewhere `PowerPoint` spaces operators as typst does. Rows at
/// text size or larger only: typst doesn't space operators in scripts, or
/// in a stacked fraction's parts or a matrix's cells in a line, which are
/// script size. `display`: whether the row is at display size, where those
/// parts and cells are at text size.
fn spaced_operators(nodes: Vec<Node>, display: bool) -> Vec<Node> {
    let quoted =
        |node: Option<&Node>| matches!(node, Some(Node::Run { spaced: true, .. }));
    let nodes: Vec<Node> =
        nodes.into_iter().map(|node| node.spaced_operators(display)).collect();
    // Alignment points are no operands, but stand between none either.
    let shown: Vec<usize> = (0..nodes.len())
        .filter(|&i| !matches!(nodes[i], Node::Align | Node::Space))
        .collect();
    // Each shown node's class, a `+` or `-` after an operand binary, as
    // typst settles them; `None` for an operand of no class.
    let mut classes: Vec<Option<MathClass>> = Vec::with_capacity(shown.len());
    for &i in &shown {
        let class = match &nodes[i] {
            Node::Op { thick, .. } => {
                Some(if *thick { MathClass::Relation } else { MathClass::Binary })
            }
            Node::Run { text, plain: false, spaced: false } => {
                single(text).and_then(default_math_class)
            }
            _ => None,
        };
        let after_operand = classes.last().is_some_and(|prev| {
            matches!(
                prev,
                None | Some(
                    MathClass::Normal
                        | MathClass::Alphabetic
                        | MathClass::Closing
                        | MathClass::Fence
                )
            )
        });
        let binary = class == Some(MathClass::Vary) && after_operand;
        classes.push(if binary { Some(MathClass::Binary) } else { class });
    }
    let mut out = nodes.clone();
    for (k, &i) in shown.iter().enumerate() {
        let Some(class) = operator_class(&nodes[i]) else { continue };
        let before = k.checked_sub(1).map(|k| &nodes[shown[k]]);
        let after = shown.get(k + 1).map(|&k| &nodes[k]);
        // Right after an alignment point, typst spaces an operator on both
        // sides, as `PowerPoint` does in an array's rows.
        let aligned = i > 0 && matches!(nodes[i - 1], Node::Align);
        let class = if aligned && class == MathClass::Vary {
            MathClass::Binary
        } else {
            classes[k].unwrap_or(class)
        };
        // A sign (`+` or `-` with no operand before it) typst sets tight.
        // After an operator set as normal text, it is normal text too:
        // `PowerPoint` would take it for a binary operator after text.
        if class == MathClass::Vary {
            if k > 0
                && matches!(out[shown[k - 1]], Node::Op { .. })
                && let Node::Run { text, .. } = &nodes[i]
            {
                out[i] = Node::Op {
                    text: text.clone(),
                    left: false,
                    right: false,
                    thick: false,
                };
            }
            continue;
        }
        let relation = class == MathClass::Relation;
        let left = aligned
            || k.checked_sub(1)
                .is_some_and(|k| side_spaced(relation, classes[k], true));
        let right = classes
            .get(k + 1)
            .is_some_and(|&next| side_spaced(relation, next, false));
        let start = before.is_none() && !aligned;
        if (quoted(before) || quoted(after) || (start && right))
            && let Node::Run { text, .. } = &nodes[i]
        {
            out[i] = Node::Op { text: text.clone(), left, right, thick: relation };
        }
    }
    out
}

/// Whether typst spaces an operator (a relation or a binary operator) on
/// the side of a neighbour of the given class, which is `before` it or
/// after it: not beside punctuation, after an opening or before a closing
/// delimiter, a relation beside a relation, or a binary operator beside a
/// relation, which takes the space. A binary operator after another
/// leaves the space to the first.
fn side_spaced(relation: bool, neighbour: Option<MathClass>, before: bool) -> bool {
    match neighbour {
        Some(MathClass::Punctuation) => false,
        Some(MathClass::Opening) if before => false,
        Some(MathClass::Closing) if !before => false,
        Some(MathClass::Relation) => false,
        Some(MathClass::Binary) => relation || !before,
        _ => true,
    }
}

/// Horizontal spacing as a space character of about its width.
fn spacing(amount: &Spacing) -> Option<Node> {
    let Spacing::Rel(rel) = amount else { return None };
    let em = rel.abs.em.get() + rel.abs.abs.to_pt() / 12.0;
    let text = if em >= 0.9 {
        "\u{2003}".repeat(em.round() as usize)
    } else if em >= 0.4 {
        "\u{2002}".into()
    } else if em >= 0.25 {
        "\u{2004}".into()
    } else if em > 0.0 {
        "\u{2009}".into()
    } else {
        return None;
    };
    Some(Node::Run { text, plain: false, spaced: false })
}

fn primes_text(count: usize) -> String {
    match count {
        1 => "′".into(),
        2 => "″".into(),
        3 => "‴".into(),
        4 => "⁗".into(),
        n => "′".repeat(n),
    }
}

/// Content in parentheses.
fn paren(body: Vec<Node>) -> Node {
    Node::Delim { open: "(".into(), close: ")".into(), body }
}

/// A matrix or vector in its delimiters, if it has any.
fn delimited(delim: typst::math::DelimiterPair, body: Vec<Node>) -> Vec<Node> {
    match (delim.open(), delim.close()) {
        (None, None) => body,
        (open, close) => vec![Node::Delim {
            open: open.map(String::from).unwrap_or_default(),
            close: close.map(String::from).unwrap_or_default(),
            body,
        }],
    }
}

/// A sequence's children, nested sequences flattened.
fn flatten(content: &Content, out: &mut Vec<Content>) {
    if let Some(sequence) = content.to_packed::<SequenceElem>() {
        for child in &sequence.children {
            flatten(child, out);
        }
    } else {
        out.push(content.clone());
    }
}

/// The text of a symbol or of text, through styles.
fn symbol_text(content: &Content) -> Option<&str> {
    if let Some(symbol) = content.to_packed::<SymbolElem>() {
        Some(symbol.text.as_str())
    } else if let Some(text) = content.to_packed::<TextElem>() {
        Some(text.text.as_str())
    } else if let Some(styled) = content.to_packed::<StyledElem>() {
        symbol_text(&styled.child)
    } else {
        None
    }
}

/// The base's character, if it is one.
fn single_char(content: &Content) -> Option<char> {
    single(symbol_text(content)?)
}

/// The text's character, if it is one.
fn single(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

/// A large operator's character (`∑`, `∫`, `⋃`, ...), if the base is one.
fn large_operator(content: &Content) -> Option<String> {
    let c = single_char(content)?;
    matches!(default_math_class(c), Some(MathClass::Large)).then(|| c.to_string())
}

fn m(name: &'static str) -> Element {
    Element::new(Some("m"), name)
}

/// An OMML property with a value (`<m:chr m:val="∑"/>`).
fn prop(name: &'static str, value: impl Into<String>) -> Element {
    Element::empty(Some("m"), name).with_ns_attr("m", "val", value)
}

/// An argument (`m:e`, `m:num`, `m:sub`, ...) holding `nodes`.
fn arg(name: &'static str, nodes: &[Node]) -> Element {
    let mut elem = m(name);
    for node in nodes {
        elem = elem.with_child(node.omml());
    }
    elem
}

impl Node {
    /// The node with [`spaced_operators`] in the rows inside it at text
    /// size or larger: an array's rows, a delimiter's content, what an
    /// operator applies to, a root's body and a fraction set in a line of
    /// its own row (at its own size); a stacked fraction's parts and a
    /// matrix's cells, one size smaller, only in a row at display size
    /// (see [`spaced_operators`]). Not scripts, limits or a root's degree.
    fn spaced_operators(self, display: bool) -> Self {
        let rows = |rows: Vec<Vec<Node>>, display: bool| -> Vec<Vec<Node>> {
            rows.into_iter().map(|row| spaced_operators(row, display)).collect()
        };
        match self {
            Self::EqArr(rows_) => Self::EqArr(rows(rows_, display)),
            Self::Delim { open, close, body } => {
                Self::Delim { open, close, body: spaced_operators(body, display) }
            }
            Self::Nary { chr, sub, sup, under, body } => Self::Nary {
                chr,
                sub,
                sup,
                under,
                body: spaced_operators(body, display),
            },
            Self::Rad { degree, body } => {
                Self::Rad { degree, body: spaced_operators(body, display) }
            }
            Self::Frac { num, den, kind: "lin", small } => Self::Frac {
                num: spaced_operators(num, display),
                den: spaced_operators(den, display),
                kind: "lin",
                small,
            },
            Self::Frac { num, den, kind, small } if display && !small => Self::Frac {
                num: spaced_operators(num, false),
                den: spaced_operators(den, false),
                kind,
                small,
            },
            Self::Matrix(cells) if display => {
                Self::Matrix(cells.into_iter().map(|row| rows(row, false)).collect())
            }
            node => node,
        }
    }

    /// How many sizes smaller than its row typst sets the node's largest
    /// text (see [`shallowest`]).
    fn shallowest(&self) -> Option<usize> {
        let smaller =
            |nodes: Option<&Vec<Node>>| nodes.and_then(|n| shallowest(n)).map(|d| d + 1);
        match self {
            Self::Run { .. } | Self::Op { .. } | Self::Nary { .. } => Some(0),
            Self::Align | Self::Space => None,
            Self::Frac { num, den, small, .. } => {
                let parts = shallowest(num).into_iter().chain(shallowest(den)).min()?;
                Some(parts + usize::from(*small))
            }
            Self::Scripts { base, sub, sup } => shallowest(base)
                .into_iter()
                .chain(smaller(sub.as_ref()))
                .chain(smaller(sup.as_ref()))
                .min(),
            Self::Limits { base, below, above } => shallowest(base)
                .into_iter()
                .chain(smaller(below.as_ref()))
                .chain(smaller(above.as_ref()))
                .min(),
            Self::Pre { base, sub, sup } => shallowest(base)
                .into_iter()
                .chain(smaller(Some(sub)))
                .chain(smaller(Some(sup)))
                .min(),
            Self::Rad { body, .. }
            | Self::Acc { base: body, .. }
            | Self::Bar { base: body, .. }
            | Self::GroupChr { base: body, .. }
            | Self::Cancel { base: body, .. } => shallowest(body),
            Self::Delim { open, close, body } => {
                if open.is_empty() && close.is_empty() {
                    shallowest(body)
                } else {
                    Some(0)
                }
            }
            Self::Matrix(rows) => {
                rows.iter().flatten().filter_map(|cell| shallowest(cell)).min()
            }
            Self::EqArr(rows) => rows.iter().filter_map(|row| shallowest(row)).min(),
        }
    }

    fn omml(&self) -> Element {
        match self {
            Self::Run { text, plain, .. } => {
                let mut r = m("r");
                if *plain && text.contains(' ') {
                    // Text with spaces is normal text, which keeps them.
                    r = r.with_child(
                        m("rPr").with_child(Element::empty(Some("m"), "nor")),
                    );
                } else if *plain {
                    r = r.with_child(m("rPr").with_child(prop("sty", "p")));
                }
                r.with_child(Element::empty(Some("a"), "rPr"))
                    .with_child(m("t").with_text(text.clone()))
            }
            Self::Op { text, left, right, thick } => {
                let space = if *thick { THICK } else { MEDIUM };
                let mut spaced = String::new();
                if *left {
                    spaced.push(space);
                }
                spaced.push_str(text);
                if *right {
                    spaced.push(space);
                }
                // Normal text keeps its spaces and adds none of its own.
                m("r")
                    .with_child(m("rPr").with_child(Element::empty(Some("m"), "nor")))
                    .with_child(Element::empty(Some("a"), "rPr"))
                    .with_child(m("t").with_text(spaced))
            }
            Self::Align => m("r")
                .with_child(Element::empty(Some("a"), "rPr"))
                .with_child(m("t").with_text("&")),
            // Not reached: a row settles its spaces.
            Self::Space => m("r")
                .with_child(Element::empty(Some("a"), "rPr"))
                .with_child(m("t").with_text(" ")),
            Self::Frac { num, den, kind, .. } => {
                let mut f = m("f");
                if *kind != "bar" {
                    f = f.with_child(m("fPr").with_child(prop("type", *kind)));
                }
                f.with_child(arg("num", num)).with_child(arg("den", den))
            }
            Self::Scripts { base, sub, sup } => match (sub, sup) {
                (Some(sub), Some(sup)) => m("sSubSup")
                    .with_child(arg("e", base))
                    .with_child(arg("sub", sub))
                    .with_child(arg("sup", sup)),
                (Some(sub), None) => {
                    m("sSub").with_child(arg("e", base)).with_child(arg("sub", sub))
                }
                (None, Some(sup)) => {
                    m("sSup").with_child(arg("e", base)).with_child(arg("sup", sup))
                }
                (None, None) => m("box").with_child(arg("e", base)),
            },
            Self::Pre { base, sub, sup } => m("sPre")
                .with_child(arg("sub", sub))
                .with_child(arg("sup", sup))
                .with_child(arg("e", base)),
            Self::Limits { base, below, above } => {
                let mut elem = arg("e", base);
                if let Some(below) = below {
                    elem = m("limLow").with_child(elem).with_child(arg("lim", below));
                }
                if let Some(above) = above {
                    let e = if below.is_some() { m("e").with_child(elem) } else { elem };
                    elem = m("limUpp").with_child(e).with_child(arg("lim", above));
                }
                if below.is_none() && above.is_none() {
                    // Not reached: limits come with a limit.
                    m("box").with_child(elem)
                } else {
                    elem
                }
            }
            Self::Nary { chr, sub, sup, under, body } => {
                let mut pr = m("naryPr")
                    .with_child(prop("chr", chr.clone()))
                    .with_child(prop("limLoc", if *under { "undOvr" } else { "subSup" }));
                if sub.is_none() {
                    pr = pr.with_child(prop("subHide", "1"));
                }
                if sup.is_none() {
                    pr = pr.with_child(prop("supHide", "1"));
                }
                m("nary")
                    .with_child(pr)
                    .with_child(arg("sub", sub.as_deref().unwrap_or_default()))
                    .with_child(arg("sup", sup.as_deref().unwrap_or_default()))
                    .with_child(arg("e", body))
            }
            Self::Rad { degree, body } => {
                let mut rad = m("rad");
                if degree.is_none() {
                    rad = rad.with_child(m("radPr").with_child(prop("degHide", "1")));
                }
                rad.with_child(arg("deg", degree.as_deref().unwrap_or_default()))
                    .with_child(arg("e", body))
            }
            Self::Acc { chr, base } => m("acc")
                .with_child(m("accPr").with_child(prop("chr", chr.to_string())))
                .with_child(arg("e", base)),
            Self::Bar { top, base } => m("bar")
                .with_child(
                    m("barPr").with_child(prop("pos", if *top { "top" } else { "bot" })),
                )
                .with_child(arg("e", base)),
            Self::GroupChr { chr, top, base } => {
                let (pos, vert) = if *top { ("top", "bot") } else { ("bot", "top") };
                m("groupChr")
                    .with_child(
                        m("groupChrPr")
                            .with_child(prop("chr", chr.to_string()))
                            .with_child(prop("pos", pos))
                            .with_child(prop("vertJc", vert)),
                    )
                    .with_child(arg("e", base))
            }
            Self::Delim { open, close, body } => {
                // Rows of a fenced matrix or cases go in as they are.
                m("d")
                    .with_child(
                        m("dPr")
                            .with_child(prop("begChr", open.clone()))
                            .with_child(prop("endChr", close.clone())),
                    )
                    .with_child(arg("e", body))
            }
            Self::Matrix(rows) => {
                let columns = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                let mut matrix = m("m").with_child(
                    m("mPr").with_child(
                        m("mcs").with_child(
                            m("mc").with_child(
                                m("mcPr")
                                    .with_child(prop("count", columns.to_string()))
                                    .with_child(prop("mcJc", "center")),
                            ),
                        ),
                    ),
                );
                // A matrix has a row of a cell at least.
                let empty = [vec![]];
                let rows = if rows.is_empty() { &empty[..] } else { &rows[..] };
                for row in rows {
                    let mut mr = m("mr");
                    for k in 0..columns {
                        mr = mr.with_child(arg(
                            "e",
                            row.get(k).map_or(&[][..], Vec::as_slice),
                        ));
                    }
                    matrix = matrix.with_child(mr);
                }
                matrix
            }
            Self::EqArr(rows) => {
                let mut arr = m("eqArr");
                for row in rows {
                    arr = arr.with_child(arg("e", row));
                }
                // An array has a row at least.
                if rows.is_empty() {
                    arr = arr.with_child(m("e"));
                }
                arr
            }
            Self::Cancel { down, up, base } => {
                let mut pr = m("borderBoxPr")
                    .with_child(prop("hideTop", "1"))
                    .with_child(prop("hideBot", "1"))
                    .with_child(prop("hideLeft", "1"))
                    .with_child(prop("hideRight", "1"));
                // The schema's order: up, then down.
                if *up {
                    pr = pr.with_child(prop("strikeBLTR", "1"));
                }
                if *down {
                    pr = pr.with_child(prop("strikeTLBR", "1"));
                }
                m("borderBox").with_child(pr).with_child(arg("e", base))
            }
        }
    }

    /// Appends the characters `PowerPoint` draws for the node.
    fn drawn(&self, out: &mut String) {
        let all = |nodes: &[Node], out: &mut String| {
            for node in nodes {
                node.drawn(out);
            }
        };
        match self {
            Self::Run { text, .. } | Self::Op { text, .. } => out.push_str(text),
            Self::Align | Self::Space => {}
            Self::Frac { num, den, kind, .. } => {
                all(num, out);
                // A slash between its parts (typst's skewed one a fraction
                // slash), but no bar or line.
                match *kind {
                    "skw" => out.push('\u{2044}'),
                    "lin" => out.push('/'),
                    _ => {}
                }
                all(den, out);
            }
            Self::Scripts { base, sub, sup }
            | Self::Limits { base, below: sub, above: sup } => {
                all(base, out);
                all(sub.as_deref().unwrap_or_default(), out);
                all(sup.as_deref().unwrap_or_default(), out);
            }
            Self::Pre { base, sub, sup } => {
                all(sub, out);
                all(sup, out);
                all(base, out);
            }
            Self::Nary { chr, sub, sup, body, .. } => {
                out.push_str(chr);
                all(sub.as_deref().unwrap_or_default(), out);
                all(sup.as_deref().unwrap_or_default(), out);
                all(body, out);
            }
            Self::Rad { degree, body } => {
                all(degree.as_deref().unwrap_or_default(), out);
                out.push('√');
                all(body, out);
            }
            Self::Acc { chr, base } | Self::GroupChr { chr, base, .. } => {
                all(base, out);
                out.push(*chr);
            }
            Self::Bar { base, .. } | Self::Cancel { base, .. } => all(base, out),
            Self::Delim { open, close, body } => {
                out.push_str(open);
                all(body, out);
                out.push_str(close);
            }
            Self::Matrix(rows) => {
                for cell in rows.iter().flatten() {
                    all(cell, out);
                }
            }
            Self::EqArr(rows) => {
                for row in rows {
                    all(row, out);
                }
            }
        }
    }

    /// Appends the node's linear form.
    fn linear(&self, out: &mut Linear) {
        match self {
            Self::Run { text, .. } => {
                // A binary operator or a relation between operands is set
                // apart, as typst spaces it, except in scripts.
                let operator = single(text).is_some_and(|c| {
                    matches!(
                        default_math_class(c),
                        Some(MathClass::Binary | MathClass::Relation | MathClass::Vary)
                    )
                });
                if operator && out.shift.is_none() && out.after_operand() {
                    out.push(" ");
                    out.push(text);
                    out.push(" ");
                } else {
                    out.push(text);
                }
            }
            Self::Op { text, left, right, .. } => {
                if *left {
                    out.push(" ");
                }
                out.push(text);
                if *right {
                    out.push(" ");
                }
            }
            Self::Align | Self::Space => {}
            Self::Frac { num, den, kind, .. } => {
                out.group(num);
                out.push(if *kind == "noBar" { " over " } else { "/" });
                out.group(den);
            }
            Self::Scripts { base, sub, sup } => {
                out.nodes(base);
                if let Some(sub) = sub {
                    out.shifted(Shift::Sub, sub);
                }
                if let Some(sup) = sup {
                    out.shifted(Shift::Sup, sup);
                }
            }
            Self::Pre { base, sub, sup } => {
                out.shifted(Shift::Sub, sub);
                out.shifted(Shift::Sup, sup);
                out.nodes(base);
            }
            Self::Limits { base, below, above } => {
                out.nodes(base);
                if let Some(below) = below {
                    out.shifted(Shift::Sub, below);
                }
                if let Some(above) = above {
                    out.shifted(Shift::Sup, above);
                }
            }
            Self::Nary { chr, sub, sup, body, .. } => {
                out.push(chr);
                if let Some(sub) = sub {
                    out.shifted(Shift::Sub, sub);
                }
                if let Some(sup) = sup {
                    out.shifted(Shift::Sup, sup);
                }
                out.nodes(body);
            }
            Self::Rad { degree, body } => {
                if let Some(degree) = degree {
                    out.shifted(Shift::Sup, degree);
                }
                out.push("√");
                out.group(body);
            }
            Self::Acc { chr, base } => {
                out.nodes(base);
                out.push(&chr.to_string());
            }
            Self::Bar { base, .. }
            | Self::GroupChr { base, .. }
            | Self::Cancel { base, .. } => out.nodes(base),
            Self::Delim { open, close, body } => {
                out.push(open);
                out.nodes(body);
                out.push(close);
            }
            Self::Matrix(rows) => {
                for (i, row) in rows.iter().enumerate() {
                    if i > 0 {
                        out.push("; ");
                    }
                    for (k, cell) in row.iter().enumerate() {
                        if k > 0 {
                            out.push(", ");
                        }
                        out.nodes(cell);
                    }
                }
            }
            Self::EqArr(rows) => {
                for (i, row) in rows.iter().enumerate() {
                    if i > 0 {
                        out.push("; ");
                    }
                    out.nodes(row);
                }
            }
        }
    }
}

/// Raised or lowered text, in an equation's linear form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shift {
    Sup,
    Sub,
}

/// An equation's linear form, built up: its pieces of text, each raised,
/// lowered or neither.
#[derive(Default)]
struct Linear {
    pieces: Vec<(String, Option<Shift>)>,
    shift: Option<Shift>,
}

impl Linear {
    fn push(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        match self.pieces.last_mut() {
            Some((last, shift)) if *shift == self.shift => last.push_str(text),
            _ => self.pieces.push((text.to_string(), self.shift)),
        }
    }

    fn nodes(&mut self, nodes: &[Node]) {
        for node in nodes {
            node.linear(self);
        }
    }

    /// Whether the text so far ends in an operand: not at its start, nor
    /// after an opening delimiter, an operator or punctuation.
    fn after_operand(&self) -> bool {
        let Some(c) = self.pieces.last().and_then(|(text, _)| text.chars().last()) else {
            return false;
        };
        !c.is_whitespace()
            && !matches!(
                default_math_class(c),
                Some(
                    MathClass::Opening
                        | MathClass::Binary
                        | MathClass::Vary
                        | MathClass::Relation
                        | MathClass::Punctuation
                        | MathClass::Large
                )
            )
    }

    /// A script: raised or lowered, unless it is in one already.
    fn shifted(&mut self, shift: Shift, nodes: &[Node]) {
        let outer = self.shift;
        self.shift = outer.or(Some(shift));
        self.nodes(nodes);
        self.shift = outer;
    }

    /// Nodes in parentheses unless they are one character, a word or
    /// already delimited.
    fn group(&mut self, nodes: &[Node]) {
        let single = match nodes {
            [Node::Delim { .. }] => true,
            [Node::Run { text, .. }] => {
                text.chars().count() <= 1 || text.chars().all(char::is_alphanumeric)
            }
            _ => false,
        };
        if !single {
            self.push("(");
        }
        self.nodes(nodes);
        if !single {
            self.push(")");
        }
    }
}
