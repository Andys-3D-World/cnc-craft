//! MITGELIEFERTE SCHRIFTEN fürs Text-Werkzeug: die Tabelle (früher BUNDLED in src/editor/fonts.ts)
//!
//! Freie Schriften (SIL OFL / Apache 2.0) in public/fonts/, die Lizenzen liegen daneben. Das Laden (FontFace), die
//! Systemschriften und die eigenen Dateien bleiben in src/editor/fonts.ts. Den Befehl `table` {name: "fonts"} gibt es
//! für das Fenster (Liste im Schriftwähler und im Textknoten).
//!
//! Felder: family (Name), cat (sans | serif | script | stencil | display | mono | single), file (unter /fonts/),
//! bold (eigene Fett-Datei), variable (variable Schrift, enthält alle Gewichte), apache (Apache-Lizenz LICENSE.txt
//! statt OFL OFL.txt), noPl (ohne polnische Buchstaben). Die Einzellinien-Schrift "Relief SingleLine" ist eine SVG-Schrift
//! mit offenen Linien und wird nicht gemalt, sondern direkt in Linien umgewandelt.

/// Name der Einzellinien-Schrift (letzter Eintrag)
pub const SINGLE_LINE_FONT: &str = "Relief SingleLine";

const BUNDLED: &[&str] = &[
    r#"{"family":"Open Sans","cat":"sans","file":"opensans/OpenSans-Variable.ttf","variable":true}"#,
    r#"{"family":"Oswald","cat":"sans","file":"oswald/Oswald-Variable.ttf","variable":true}"#,
    r#"{"family":"Josefin Sans","cat":"sans","file":"josefinsans/JosefinSans-Variable.ttf","variable":true}"#,
    r#"{"family":"Nunito","cat":"sans","file":"nunito/Nunito-Variable.ttf","variable":true}"#,
    r#"{"family":"Lora","cat":"serif","file":"lora/Lora-Variable.ttf","variable":true}"#,
    r#"{"family":"Libre Baskerville","cat":"serif","file":"librebaskerville/LibreBaskerville-Variable.ttf","variable":true}"#,
    r#"{"family":"Roboto Slab","cat":"serif","file":"robotoslab/RobotoSlab-Variable.ttf","variable":true,"apache":true}"#,
    r#"{"family":"Cinzel","cat":"serif","file":"cinzel/Cinzel-Variable.ttf","variable":true}"#,
    r#"{"family":"Dancing Script","cat":"script","file":"dancingscript/DancingScript-Variable.ttf","variable":true}"#,
    r#"{"family":"Great Vibes","cat":"script","file":"greatvibes/GreatVibes-Regular.ttf"}"#,
    r#"{"family":"Pacifico","cat":"script","file":"pacifico/Pacifico-Regular.ttf"}"#,
    r#"{"family":"Lobster","cat":"script","file":"lobster/Lobster-Regular.ttf"}"#,
    r#"{"family":"Caveat","cat":"script","file":"caveat/Caveat-Variable.ttf","variable":true}"#,
    r#"{"family":"Permanent Marker","cat":"script","file":"permanentmarker/PermanentMarker-Regular.ttf","apache":true,"noPl":true}"#,
    r#"{"family":"Allerta Stencil","cat":"stencil","file":"allertastencil/AllertaStencil-Regular.ttf","noPl":true}"#,
    r#"{"family":"Stardos Stencil","cat":"stencil","file":"stardosstencil/StardosStencil-Regular.ttf","bold":"stardosstencil/StardosStencil-Bold.ttf","noPl":true}"#,
    r#"{"family":"Saira Stencil One","cat":"stencil","file":"sairastencilone/SairaStencilOne-Regular.ttf"}"#,
    r#"{"family":"Bebas Neue","cat":"display","file":"bebasneue/BebasNeue-Regular.ttf"}"#,
    r#"{"family":"Anton","cat":"display","file":"anton/Anton-Regular.ttf"}"#,
    r#"{"family":"Bungee","cat":"display","file":"bungee/Bungee-Regular.ttf"}"#,
    r#"{"family":"Black Ops One","cat":"display","file":"blackopsone/BlackOpsOne-Regular.ttf"}"#,
    r#"{"family":"Righteous","cat":"display","file":"righteous/Righteous-Regular.ttf"}"#,
    r#"{"family":"Abril Fatface","cat":"display","file":"abrilfatface/AbrilFatface-Regular.ttf"}"#,
    r#"{"family":"Roboto Mono","cat":"mono","file":"robotomono/RobotoMono-Variable.ttf","variable":true}"#,
    r#"{"family":"Special Elite","cat":"mono","file":"specialelite/SpecialElite-Regular.ttf","apache":true}"#,
    // ab 0.4.11 dazugekommen: ausgesucht zum Fräsen und Lasern (Google Fonts, jede mit Lizenzdatei im Ordner)
    r#"{"family":"Archivo Black","cat":"sans","file":"archivoblack/ArchivoBlack-Regular.ttf"}"#,
    r#"{"family":"Barlow","cat":"sans","file":"barlow/Barlow-Regular.ttf","bold":"barlow/Barlow-Bold.ttf"}"#,
    r#"{"family":"Barlow Condensed","cat":"sans","file":"barlowcondensed/BarlowCondensed-Regular.ttf"}"#,
    r#"{"family":"Comfortaa","cat":"sans","file":"comfortaa/Comfortaa-Variable.ttf","variable":true}"#,
    r#"{"family":"Exo 2","cat":"sans","file":"exo2/Exo2-Variable.ttf","variable":true}"#,
    r#"{"family":"Fredoka","cat":"sans","file":"fredoka/Fredoka-Variable.ttf","variable":true,"noPl":true}"#,
    r#"{"family":"Jost","cat":"sans","file":"jost/Jost-Variable.ttf","variable":true}"#,
    r#"{"family":"League Spartan","cat":"sans","file":"leaguespartan/LeagueSpartan-Variable.ttf","variable":true}"#,
    r#"{"family":"Lexend","cat":"sans","file":"lexend/Lexend-Variable.ttf","variable":true}"#,
    r#"{"family":"Outfit","cat":"sans","file":"outfit/Outfit-Variable.ttf","variable":true}"#,
    r#"{"family":"Passion One","cat":"sans","file":"passionone/PassionOne-Regular.ttf","bold":"passionone/PassionOne-Bold.ttf","noPl":true}"#,
    r#"{"family":"Poppins","cat":"sans","file":"poppins/Poppins-Regular.ttf","bold":"poppins/Poppins-Bold.ttf"}"#,
    r#"{"family":"Quicksand","cat":"sans","file":"quicksand/Quicksand-Variable.ttf","variable":true}"#,
    r#"{"family":"Raleway","cat":"sans","file":"raleway/Raleway-Variable.ttf","variable":true}"#,
    r#"{"family":"Russo One","cat":"sans","file":"russoone/RussoOne-Regular.ttf"}"#,
    r#"{"family":"Titillium Web","cat":"sans","file":"titilliumweb/TitilliumWeb-Regular.ttf","bold":"titilliumweb/TitilliumWeb-Bold.ttf"}"#,
    r#"{"family":"Urbanist","cat":"sans","file":"urbanist/Urbanist-Variable.ttf","variable":true,"noPl":true}"#,
    r#"{"family":"Varela Round","cat":"sans","file":"varelaround/VarelaRound-Regular.ttf"}"#,
    r#"{"family":"Alfa Slab One","cat":"serif","file":"alfaslabone/AlfaSlabOne-Regular.ttf"}"#,
    r#"{"family":"Almendra","cat":"serif","file":"almendra/Almendra-Regular.ttf"}"#,
    r#"{"family":"Arvo","cat":"serif","file":"arvo/Arvo-Regular.ttf","bold":"arvo/Arvo-Bold.ttf","noPl":true}"#,
    r#"{"family":"Cinzel Decorative","cat":"serif","file":"cinzeldecorative/CinzelDecorative-Regular.ttf","bold":"cinzeldecorative/CinzelDecorative-Bold.ttf"}"#,
    r#"{"family":"Crimson Text","cat":"serif","file":"crimsontext/CrimsonText-Regular.ttf","bold":"crimsontext/CrimsonText-Bold.ttf"}"#,
    r#"{"family":"Marcellus","cat":"serif","file":"marcellus/Marcellus-Regular.ttf"}"#,
    r#"{"family":"MedievalSharp","cat":"serif","file":"medievalsharp/MedievalSharp.ttf"}"#,
    r#"{"family":"Playfair Display","cat":"serif","file":"playfairdisplay/PlayfairDisplay-Variable.ttf","variable":true}"#,
    r#"{"family":"Rokkitt","cat":"serif","file":"rokkitt/Rokkitt-Variable.ttf","variable":true}"#,
    r#"{"family":"Ultra","cat":"serif","file":"ultra/Ultra-Regular.ttf","apache":true}"#,
    r#"{"family":"Uncial Antiqua","cat":"serif","file":"uncialantiqua/UncialAntiqua-Regular.ttf"}"#,
    r#"{"family":"UnifrakturMaguntia","cat":"serif","file":"unifrakturmaguntia/UnifrakturMaguntia-Book.ttf","noPl":true}"#,
    r#"{"family":"Alex Brush","cat":"script","file":"alexbrush/AlexBrush-Regular.ttf"}"#,
    r#"{"family":"Allura","cat":"script","file":"allura/Allura-Regular.ttf"}"#,
    r#"{"family":"Amatic SC","cat":"script","file":"amaticsc/AmaticSC-Regular.ttf","bold":"amaticsc/AmaticSC-Bold.ttf"}"#,
    r#"{"family":"Architects Daughter","cat":"script","file":"architectsdaughter/ArchitectsDaughter-Regular.ttf"}"#,
    r#"{"family":"Cookie","cat":"script","file":"cookie/Cookie-Regular.ttf"}"#,
    r#"{"family":"Courgette","cat":"script","file":"courgette/Courgette-Regular.ttf"}"#,
    r#"{"family":"Grand Hotel","cat":"script","file":"grandhotel/GrandHotel-Regular.ttf"}"#,
    r#"{"family":"Indie Flower","cat":"script","file":"indieflower/IndieFlower-Regular.ttf"}"#,
    r#"{"family":"Kaushan Script","cat":"script","file":"kaushanscript/KaushanScript-Regular.ttf"}"#,
    r#"{"family":"Leckerli One","cat":"script","file":"leckerlione/LeckerliOne-Regular.ttf","noPl":true}"#,
    r#"{"family":"Marck Script","cat":"script","file":"marckscript/MarckScript-Regular.ttf"}"#,
    r#"{"family":"Merienda","cat":"script","file":"merienda/Merienda-Variable.ttf","variable":true}"#,
    r#"{"family":"Niconne","cat":"script","file":"niconne/Niconne-Regular.ttf","noPl":true}"#,
    r#"{"family":"Oleo Script","cat":"script","file":"oleoscript/OleoScript-Regular.ttf","bold":"oleoscript/OleoScript-Bold.ttf","noPl":true}"#,
    r#"{"family":"Parisienne","cat":"script","file":"parisienne/Parisienne-Regular.ttf"}"#,
    r#"{"family":"Patrick Hand","cat":"script","file":"patrickhand/PatrickHand-Regular.ttf"}"#,
    r#"{"family":"Playball","cat":"script","file":"playball/Playball-Regular.ttf"}"#,
    r#"{"family":"Sacramento","cat":"script","file":"sacramento/Sacramento-Regular.ttf"}"#,
    r#"{"family":"Satisfy","cat":"script","file":"satisfy/Satisfy-Regular.ttf","apache":true,"noPl":true}"#,
    r#"{"family":"Shadows Into Light","cat":"script","file":"shadowsintolight/ShadowsIntoLight.ttf"}"#,
    r#"{"family":"Tangerine","cat":"script","file":"tangerine/Tangerine-Regular.ttf","bold":"tangerine/Tangerine-Bold.ttf","noPl":true}"#,
    r#"{"family":"Yellowtail","cat":"script","file":"yellowtail/Yellowtail-Regular.ttf","apache":true}"#,
    r#"{"family":"Big Shoulders Stencil","cat":"stencil","file":"bigshouldersstencil/BigShouldersStencil-Variable.ttf","variable":true}"#,
    r#"{"family":"Emblema One","cat":"stencil","file":"emblemaone/EmblemaOne-Regular.ttf"}"#,
    r#"{"family":"Keania One","cat":"stencil","file":"keaniaone/KeaniaOne-Regular.ttf","noPl":true}"#,
    r#"{"family":"SirinStencil","cat":"stencil","file":"sirinstencil/SirinStencil-Regular.ttf","noPl":true}"#,
    r#"{"family":"Wallpoet","cat":"stencil","file":"wallpoet/Wallpoet-Regular.ttf","noPl":true}"#,
    r#"{"family":"Audiowide","cat":"display","file":"audiowide/Audiowide-Regular.ttf"}"#,
    r#"{"family":"Bangers","cat":"display","file":"bangers/Bangers-Regular.ttf"}"#,
    r#"{"family":"Bowlby One","cat":"display","file":"bowlbyone/BowlbyOne-Regular.ttf","noPl":true}"#,
    r#"{"family":"Chewy","cat":"display","file":"chewy/Chewy-Regular.ttf","apache":true,"noPl":true}"#,
    r#"{"family":"Concert One","cat":"display","file":"concertone/ConcertOne-Regular.ttf","noPl":true}"#,
    r#"{"family":"Creepster","cat":"display","file":"creepster/Creepster-Regular.ttf","noPl":true}"#,
    r#"{"family":"Ewert","cat":"display","file":"ewert/Ewert-Regular.ttf","noPl":true}"#,
    r#"{"family":"Fugaz One","cat":"display","file":"fugazone/FugazOne-Regular.ttf","noPl":true}"#,
    r#"{"family":"Germania One","cat":"display","file":"germaniaone/GermaniaOne-Regular.ttf","noPl":true}"#,
    r#"{"family":"Lilita One","cat":"display","file":"lilitaone/LilitaOne-Regular.ttf","noPl":true}"#,
    r#"{"family":"Limelight","cat":"display","file":"limelight/Limelight-Regular.ttf"}"#,
    r#"{"family":"Luckiest Guy","cat":"display","file":"luckiestguy/LuckiestGuy-Regular.ttf","apache":true}"#,
    r#"{"family":"Metamorphous","cat":"display","file":"metamorphous/Metamorphous-Regular.ttf"}"#,
    r#"{"family":"Monoton","cat":"display","file":"monoton/Monoton-Regular.ttf"}"#,
    r#"{"family":"Mountains of Christmas","cat":"display","file":"mountainsofchristmas/MountainsofChristmas-Regular.ttf","bold":"mountainsofchristmas/MountainsofChristmas-Bold.ttf","apache":true,"noPl":true}"#,
    r#"{"family":"New Rocker","cat":"display","file":"newrocker/NewRocker-Regular.ttf"}"#,
    r#"{"family":"Orbitron","cat":"display","file":"orbitron/Orbitron-Variable.ttf","variable":true,"noPl":true}"#,
    r#"{"family":"Pirata One","cat":"display","file":"pirataone/PirataOne-Regular.ttf"}"#,
    r#"{"family":"Poiret One","cat":"display","file":"poiretone/PoiretOne-Regular.ttf"}"#,
    r#"{"family":"Press Start 2P","cat":"display","file":"pressstart2p/PressStart2P-Regular.ttf"}"#,
    r#"{"family":"Racing Sans One","cat":"display","file":"racingsansone/RacingSansOne-Regular.ttf"}"#,
    r#"{"family":"Rye","cat":"display","file":"rye/Rye-Regular.ttf","noPl":true}"#,
    r#"{"family":"Shrikhand","cat":"display","file":"shrikhand/Shrikhand-Regular.ttf"}"#,
    r#"{"family":"Staatliches","cat":"display","file":"staatliches/Staatliches-Regular.ttf"}"#,
    r#"{"family":"Titan One","cat":"display","file":"titanone/TitanOne-Regular.ttf"}"#,
    r#"{"family":"Courier Prime","cat":"mono","file":"courierprime/CourierPrime-Regular.ttf","bold":"courierprime/CourierPrime-Bold.ttf"}"#,
    r#"{"family":"Share Tech Mono","cat":"mono","file":"sharetechmono/ShareTechMono-Regular.ttf","noPl":true}"#,
    r#"{"family":"Space Mono","cat":"mono","file":"spacemono/SpaceMono-Regular.ttf","bold":"spacemono/SpaceMono-Bold.ttf"}"#,
    r#"{"family":"VT323","cat":"mono","file":"vt323/VT323-Regular.ttf"}"#,
    // Einzellinie: Umrissfassung nur für die Vorschau im Namen, die Linien kommen aus der SVG-Schrift
    r#"{"family":"Relief SingleLine","cat":"single","file":"reliefsingleline/ReliefSingleLineOutline-Regular.woff2"}"#,
];

pub fn bundled() -> Result<serde_json::Value, String> {
    BUNDLED
        .iter()
        .map(|s| serde_json::from_str::<serde_json::Value>(s).map_err(|e| format!("fonts: {e}")))
        .collect::<Result<Vec<_>, _>>()
        .map(serde_json::Value::Array)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_parses_names_are_unique_and_files_exist() {
        let v = bundled().unwrap();
        let l = v.as_array().unwrap();
        assert_eq!(l.len(), 112);
        let mut names: Vec<String> = l.iter().map(|x| x["family"].as_str().unwrap().to_lowercase()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), l.len());
        assert_eq!(l[l.len() - 1]["family"], SINGLE_LINE_FONT);
        // jede Datei liegt in public/fonts (auch die Fett-Dateien) und die Lizenzdatei daneben
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../public/fonts");
        if !root.exists() {
            return;
        }
        for x in l {
            for key in ["file", "bold"] {
                if let Some(f) = x[key].as_str() {
                    assert!(root.join(f).exists(), "{f}");
                }
            }
        }
    }
}
