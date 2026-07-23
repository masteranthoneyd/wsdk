#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Distribution {
    Temurin,
    Microsoft,
    Corretto,
    Zulu,
    Liberica,
    OpenJdk,
    GraalVmCommunity,
}

impl Distribution {
    pub const ALL: [Self; 7] = [
        Self::Temurin,
        Self::Microsoft,
        Self::Corretto,
        Self::Zulu,
        Self::Liberica,
        Self::OpenJdk,
        Self::GraalVmCommunity,
    ];

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|distribution| distribution.id() == id)
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Temurin => "temurin",
            Self::Microsoft => "microsoft",
            Self::Corretto => "corretto",
            Self::Zulu => "zulu",
            Self::Liberica => "liberica",
            Self::OpenJdk => "openjdk",
            Self::GraalVmCommunity => "graalvm-community",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Temurin => "Eclipse Temurin",
            Self::Microsoft => "Microsoft Build of OpenJDK",
            Self::Corretto => "Amazon Corretto",
            Self::Zulu => "Azul Zulu Community",
            Self::Liberica => "BellSoft Liberica JDK",
            Self::OpenJdk => "OpenJDK",
            Self::GraalVmCommunity => "GraalVM Community Edition",
        }
    }
}
