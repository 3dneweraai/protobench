//! The steps as a page of their own: to be printed, or read on a phone beside
//! the breadboard. It is one file that needs nothing else, and no network.

use std::fmt::Write as _;

use protobench_project::Project;

use crate::{
    Assembly, What,
    drawing::{boards, escaped, ink},
};

/// How the page looks, on a screen and on paper. It is all here, and in no
/// `style` of its own on anything: the page of a project shows it with a policy
/// that lets in this one, by its hash, and no other. Two steps are side by side
/// where there is room, and none is cut by the end of a sheet.
const STYLE: &str = "\
:root{color-scheme:light}\
*{box-sizing:border-box}\
body{margin:0 auto;max-width:1000px;padding:24px 16px 48px;color:#1d1d1f;background:#fff;\
font:15px/1.45 Inter,system-ui,-apple-system,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;overflow-wrap:anywhere}\
h1{font-size:26px;line-height:1.2;margin:0 0 4px}\
h2{font-size:17px;margin:28px 0 10px}\
p{margin:0 0 8px}\
.dim{color:#5b5b62}\
.need{margin:0;padding:0;list-style:none;columns:2 280px;column-gap:28px}\
.need li{break-inside:avoid;padding:3px 0}\
.need small{display:block;color:#5b5b62;padding-left:23px}\
input{width:15px;height:15px;margin:0 8px 0 0;vertical-align:-2px;accent-color:#0a7d86}\
.steps{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,400px),1fr));gap:14px}\
.step{break-inside:avoid;border:1px solid #d5d3cc;border-radius:10px;overflow:hidden}\
.step svg{display:block;width:100%;border-bottom:1px solid #e4e2da}\
.told{padding:10px 14px 12px}\
.told h3{font-size:16px;line-height:1.25;margin:0;display:flex;align-items:baseline;gap:8px}\
.told h3 label{flex:1}\
.count{color:#5b5b62;font-size:12px;font-weight:400;white-space:nowrap}\
.name{color:#5b5b62;font-size:13px;margin:1px 0 0 23px}\
table{border-collapse:collapse;margin:8px 0 0}\
td{padding:2px 14px 2px 0;vertical-align:baseline}\
td:last-child{font-weight:600}\
.color{vertical-align:1px;margin-right:7px}\
.boards{position:absolute}\
.care,.note{font-size:13.5px;margin:8px 0 0}\
.care{border-left:3px solid #d98a1c;padding-left:9px}\
.note{color:#5b5b62}\
@media print{body{padding:0;max-width:none;font-size:11.5px}\
.steps{grid-template-columns:1fr 1fr;gap:9px}.told{padding:6px 10px 8px}\
.told h3{font-size:13px}.care,.note{font-size:10.5px;margin-top:5px}h2{break-after:avoid}\
*{print-color-adjust:exact;-webkit-print-color-adjust:exact}@page{margin:12mm}}";

/// The words of the page itself, in English and in Portuguese.
struct Told {
    language: &'static str,
    title: &'static str,
    need: &'static str,
    of: &'static str,
    done: [&'static str; 2],
    made: &'static str,
}

const TOLD: [Told; 2] = [
    Told {
        language: "en",
        title: "building it, step by step",
        need: "What you need",
        of: "of",
        done: [
            "It is all built",
            "Send the program to the board, and it should do what it does on the bench. If it does \
             not, take the cable out and go over the steps again: most of the time it is a wire or \
             a leg one hole over.",
        ],
        made: "Made by Protobench from the project",
    },
    Told {
        language: "pt-BR",
        title: "montagem passo a passo",
        need: "O que você precisa",
        of: "de",
        done: [
            "Está tudo montado",
            "Envie o programa pra placa, e ela deve fazer o que faz na bancada. Se não fizer, tire \
             o cabo e confira os passos de novo: quase sempre é um fio ou uma perna um furo pro \
             lado.",
        ],
        made: "Feito pelo Protobench a partir do projeto",
    },
];

impl Assembly {
    /// All of the steps as an HTML page, with a picture of each: in English
    /// with 0, and in Portuguese with 1. `project` is the one the steps were
    /// made from, for the list of what it takes.
    // Writing to a string never fails.
    pub fn page(&self, project: &Project, language: usize) -> String {
        let language = language.min(1);
        let told = &TOLD[language];
        let name = escaped(&project.name);
        let mut page = String::new();
        let _ = write!(
            page,
            "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
             <title>{name}: {}</title><style>{STYLE}</style></head><body>\n",
            told.language, told.title
        );
        // The boards are drawn once, and every picture has them from here.
        let _ = write!(
            page,
            "<svg class=\"boards\" width=\"0\" height=\"0\" aria-hidden=\"true\" \
             font-family=\"Inter, Helvetica, Arial, sans-serif\"><defs>{}</defs></svg>\n\
             <h1>{name}</h1><p class=\"dim\">{}</p>\n<h2>{}</h2><ul class=\"need\">",
            boards(self.project().board),
            capital(told.title),
            told.need
        );
        for buy in project.shopping() {
            let what = escaped(&buy.good.name()[language]);
            let purpose = escaped(&project.purpose_words(&buy)[language]);
            let _ = write!(
                page,
                "<li><label><input type=\"checkbox\">{} × {what}</label>",
                buy.count
            );
            if !purpose.is_empty() {
                let _ = write!(page, "<small>{purpose}</small>");
            }
            page.push_str("</li>");
        }
        page.push_str("</ul>\n");

        let count = self.steps().len();
        let mut stage = None;
        for (n, step) in self.steps().iter().enumerate() {
            if stage != Some(step.stage) {
                if stage.is_some() {
                    page.push_str("</div>\n");
                }
                stage = Some(step.stage);
                let title = step.stage.title()[language];
                let _ = write!(page, "<h2>{title}</h2><div class=\"steps\">");
            }
            let of = format!("{} {} {count}", n + 1, told.of);
            self.told(&mut page, n, &of, language);
        }
        page.push_str("</div>\n");
        let [title, text] = told.done;
        let _ = write!(
            page,
            "<h2>{title}</h2><p>{text}</p><p class=\"dim\">{}",
            told.made
        );
        if let Some(author) = &project.author {
            let _ = write!(page, " · {}", escaped(author));
        }
        page.push_str("</p></body></html>\n");
        page
    }

    /// One step: its picture, and what it says.
    fn told(&self, page: &mut String, n: usize, of: &str, language: usize) {
        let Some(step) = self.steps().get(n) else {
            return;
        };
        let words = self.words(*step);
        let title = escaped(&words.title[language]);
        let _ = write!(
            page,
            "<section class=\"step\">{}<div class=\"told\"><h3><label>\
             <input type=\"checkbox\">{title}</label><span class=\"count\">{of}</span></h3>",
            self.picture(n, "")
        );
        if let Some(name) = &words.name {
            let _ = write!(page, "<p class=\"name\">{}</p>", escaped(name));
        }
        let color = match step.what {
            What::Wire(n) => self.project().wires.get(n).map(|wire| ink(&wire.color)),
            _ => None,
        };
        if !words.spots.is_empty() {
            page.push_str("<table>");
            for spot in &words.spots {
                let leg = spot.leg.as_ref().map(|leg| escaped(&leg[language]));
                let leg = leg.or_else(|| {
                    let color = color?;
                    Some(format!(
                        "<svg class=\"color\" width=\"28\" height=\"8\"><rect x=\"1\" y=\"1\" \
                         width=\"26\" height=\"6\" rx=\"3\" fill=\"{color}\" stroke=\"#85868b\"/></svg>"
                    ))
                });
                let at = escaped(&spot.words[language]);
                let _ = write!(
                    page,
                    "<tr><td>{}</td><td>{at}</td></tr>",
                    leg.unwrap_or_else(|| "•".to_owned())
                );
            }
            page.push_str("</table>");
        }
        for note in &words.notes {
            let class = if note.is_care { "care" } else { "note" };
            let text = escaped(&note.text[language]);
            let _ = write!(page, "<p class=\"{class}\">{text}</p>");
        }
        page.push_str("</div></section>");
    }
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}
