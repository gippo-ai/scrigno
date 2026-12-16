//! Italian words for memorable passwords (our own list; the original ships its own per language)
//! and pronounceable syllables used when "full words" is off.

pub const WORDS_IT: &[&str] = &[
    "abete", "acero", "acqua", "aereo", "agosto", "albero", "alce", "alga", "allegro", "alloro", "altare", "amaca",
    "ambra", "amico", "ancora", "anello", "angolo", "anguria", "anima", "anitra", "antenna", "aquila", "arancia",
    "arco", "argento", "aria", "armadio", "arpa", "asino", "astro", "atlante", "attimo", "aurora", "autunno", "avena",
    "azzurro", "balcone", "balena", "bambola", "banana", "banco", "bandiera", "barca", "basilico", "battello", "becco",
    "bello", "betulla", "bicchiere", "biglia", "binario", "biscotto", "bisonte", "borgo", "bosco", "bottone", "bravo",
    "brezza", "brina", "bruco", "bussola", "cabina", "cactus", "calamaro", "caldo", "camino", "campana", "campo",
    "canale", "candela", "canguro", "cantina", "canzone", "capanna", "capra", "carbone", "carota", "carretto", "casa",
    "castagna", "castello", "cavallo", "caverna", "cedro", "cervo", "chiave", "chiodo", "cielo", "ciliegia", "cipolla",
    "cipresso", "citta", "civetta", "cocco", "colle", "colomba", "colore", "cometa", "conchiglia", "coniglio",
    "coperta", "corallo", "corda", "corno", "corvo", "cosmo", "costa", "cotone", "cratere", "criceto", "cristallo",
    "cuore", "cupola", "cuscino", "delfino", "deserto", "diamante", "divano", "dolce", "domino", "drago", "duna",
    "eclissi", "edera", "elefante", "elica", "erba", "estate", "etere", "fagiolo", "falco", "falena", "farfalla",
    "faro", "fata", "favola", "felce", "fenice", "ferro", "festa", "fiaba", "fico", "fieno", "filo", "finestra",
    "fiocco", "fiore", "fiume", "foca", "foglia", "fontana", "foresta", "formica", "forno", "fragola", "frana",
    "freccia", "fresco", "fumo", "fungo", "gabbiano", "galassia", "gallo", "gamba", "gatto", "gelato", "gelso",
    "geranio", "ghianda", "ghiro", "giacca", "giardino", "giglio", "ginepro", "giocattolo", "giorno", "giraffa",
    "girasole", "globo", "goccia", "gomitolo", "gondola", "grano", "granchio", "grillo", "grotta", "gufo", "iceberg",
    "idea", "isola", "lago", "lampada", "lana", "lancia", "lanterna", "lavanda", "legno", "lente", "leone", "lepre",
    "letto", "libro", "lima", "limone", "lince", "lino", "lira", "lontra", "luce", "luna", "lupo", "macina", "madia",
    "maglia", "mais", "mandorla", "mango", "mantello", "mappa", "mare", "margherita", "marmo", "martello", "maschera",
    "matita", "mattone", "medusa", "mela", "melone", "menta", "mercato", "merlo", "miele", "minestra", "mirtillo",
    "molla", "mondo", "montagna", "mora", "mosaico", "mulino", "muschio", "musica", "narciso", "nave", "nebbia",
    "neve", "nido", "nocciola", "noce", "nodo", "notte", "nuvola", "oasi", "oca", "occhiale", "oceano", "olio",
    "olivo", "ombra", "ombrello", "onda", "orbita", "orchidea", "orologio", "orso", "orto", "ostrica", "pacco",
    "padella", "paglia", "palazzo", "palla", "palma", "panda", "pane", "pantera", "papavero", "parco", "passero",
    "pasta", "patata", "pavone", "pecora", "penna", "pepe", "pera", "perla", "pesca", "pesce", "petalo", "pettine",
    "piano", "pianeta", "piatto", "piazza", "piccione", "pietra", "pigna", "pino", "pioggia", "pirata", "piuma",
    "pizza", "polpo", "pomodoro", "ponte", "porto", "prato", "prisma", "prugna", "pulce", "quadro", "quaderno",
    "quercia", "radice", "ragno", "rame", "ramo", "rana", "razzo", "remo", "riccio", "riso", "roccia", "rondine",
    "rosa", "rubino", "ruota", "rugiada", "sabbia", "sale", "salice", "salmone", "salvia", "sandalo", "sapone",
    "sasso", "scala", "scarpa", "scatola", "scoglio", "scrigno", "secchio", "sedano", "sedia", "segale", "sentiero",
    "serpente", "seta", "sirena", "slitta", "sole", "sorriso", "spada", "spiaggia", "spiga", "spugna", "squalo",
    "stagno", "stella", "stivale", "strada", "struzzo", "sughero", "susina", "tamburo", "tappeto", "tartaruga",
    "tavolo", "tazza", "teatro", "telescopio", "tempesta", "tenda", "terra", "tesoro", "tigre", "timo", "toro",
    "torre", "torta", "tramonto", "treno", "trifoglio", "tromba", "trota", "tulipano", "tuono", "uccello", "ulivo",
    "uovo", "uragano", "uva", "vaso", "vela", "velluto", "vento", "verde", "vetro", "viaggio", "vigna", "viola",
    "violino", "vipera", "volpe", "vulcano", "zaino", "zebra", "zenzero", "zucca", "zucchero", "acciuga", "agnello",
    "airone", "alpaca", "ametista", "anfora", "arnia", "aroma", "bacca", "badile", "baita", "bambu", "barile",
    "bastone", "biancospino", "borraccia", "bosso", "botte", "bufalo", "burrone", "cammello", "canapa", "canoa",
    "capriolo", "carciofo", "cardellino", "carrozza", "cascata", "catena", "cerchio", "cesto", "chitarra", "cicala",
    "cicogna", "coccinella", "collana", "compasso", "corteccia",
];

/// Syllables for "not full words": consonant + vowel, optionally a closing consonant.
pub fn syllables() -> Vec<String> {
    const C: &[&str] = &["b", "c", "d", "f", "g", "l", "m", "n", "p", "r", "s", "t", "v", "z"];
    const V: &[&str] = &["a", "e", "i", "o", "u"];
    const END: &[&str] = &["", "l", "n", "r", "s"];
    let mut out = Vec::new();
    for c in C {
        for v in V {
            for e in END {
                out.push(format!("{c}{v}{e}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn unique() {
        let mut v: Vec<&str> = super::WORDS_IT.to_vec();
        v.sort();
        let n = v.len();
        v.dedup();
        assert_eq!(n, v.len());
        assert_eq!(super::syllables().len(), 14 * 5 * 5);
    }
}
