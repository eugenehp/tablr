//! LaTeX engines tablr can drive (native builds run them; the type is shared).

use clap::ValueEnum;

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Xelatex,
    Lualatex,
    Pdflatex,
    Tectonic,
}

impl Engine {
    pub fn binary(self) -> &'static str {
        match self {
            Engine::Xelatex => "xelatex",
            Engine::Lualatex => "lualatex",
            Engine::Pdflatex => "pdflatex",
            Engine::Tectonic => "tectonic",
        }
    }
}
