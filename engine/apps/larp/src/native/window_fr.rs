//! Nebula: the French words of the preparation window. Only what is drawn is translated: the log and the launcher's lines stay as they are.
//! A text this file does not know is drawn in English; `NEBULA_LANG=en` keeps all of it English, as in the game's menu.

/// (English, French.) Longer texts stand before those they contain.
const WORDS: &[(&str, &str)] = &[
    ("Start classic keeps what is made and starts the classic version this time.", "Classique garde ce qui est fait et lance le moteur classique cette fois."),
    ("Play now keeps what is made and uses the old shaders; the next start goes on.", "Jouer garde ce qui est fait ; la suite se fera au prochain lancement."),
    ("Play now keeps what is built; the rest is built after you close the game.", "Jouer garde ce qui est fait ; le reste se fera quand tu fermeras le jeu."),
    ("Made once from your own game files. It all stays on this PC.", "Fait une seule fois, avec ton jeu. Tout reste sur ce PC."),
    ("Made once from your own game files. This first session may stutter; later ones less.", "Fait une seule fois. La première partie peut saccader, les suivantes moins."),
    ("The game's shaders here were made by another Tequila. This one makes its own.", "Les shaders viennent d'une autre version du moteur : ils sont refaits."),
    ("Built once, so the game does not stop to make them while you play.", "Fait une seule fois, pour que le jeu ne s'arrête pas pendant la partie."),
    ("Making pipelines. A slow one can take seconds.", "Préparation des pipelines. Certains prennent plusieurs secondes."),
    ("Still working: no new count for ", "Toujours en cours : rien de nouveau depuis "),
    (" s. Large pipelines take a while.", " s. Les gros pipelines sont longs."),
    ("Preparing native shaders", "Préparation du moteur natif"),
    ("Next: building pipelines.", "Ensuite : préparation des pipelines."),
    ("Converting the game's shaders", "conversion des shaders"),
    ("Reading what is already made", "Lecture de ce qui est déjà fait"),
    ("Preparing the game", "Préparation du jeu"),
    ("Building pipelines", "préparation des pipelines"),
    ("about a minute left", "encore une minute environ"),
    (" min left", " min restantes"),
    (" in this step)", ")"),
    (" in this step", " pour cette étape"),
    ("Getting started", "Démarrage"),
    ("Start classic", "Classique"),
    ("Play now", "Jouer maintenant"),
    ("Counting", "Calcul en cours"),
    ("Cancel", "Annuler"),
    ("Quit", "Quitter"),
    ("Done", "Terminé"),
    ("about ", "environ "),
    ("Step ", "Étape "),
    (" of ", " sur "),
];

pub(super) fn say(text: &str) -> String {
    if std::env::var("NEBULA_LANG").is_ok_and(|v| v.trim().eq_ignore_ascii_case("en")) {
        return text.to_owned();
    }
    WORDS.iter().fold(text.to_owned(), |text, (en, fr)| if text.contains(en) { text.replace(en, fr) } else { text })
}

#[cfg(test)]
mod tests {
    use super::say;

    #[test]
    fn the_window_speaks_french() {
        assert_eq!(say("Step 2 of 2: Building pipelines  (7:05 in this step)"), "Étape 2 sur 2: préparation des pipelines  (7:05)");
        assert_eq!(say("41,000 of 83,559 pipelines  (50 %)  about 6 min left"), "41,000 sur 83,559 pipelines  (50 %)  environ 6 min restantes");
        assert_eq!(say("30 %  about 4 min left in this step"), "30 %  environ 4 min restantes pour cette étape");
        for look in [&super::super::MAKING, &super::super::MAKING_FIRST, &super::super::UPDATING, &super::super::PREPARING, &super::super::PREPARE_MAKING, &super::super::PREPARE_PIPELINES] {
            for text in [look.title, look.about, look.play, look.play_about] {
                assert!(text.is_empty() || say(text) != text, "{text}");
            }
        }
    }
}
