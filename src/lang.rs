//! The languages of the interface. The English text is the key; what is
//! printed on the mixer (MUTE, SOLO, MAIN, GAIN …) and the names of the
//! effects stay as they are there.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Pl,
    De,
    Es,
    Fr,
    /// Also for a language only a newer version knows.
    #[default]
    #[serde(other)]
    En,
}

impl Lang {
    pub const ALL: [Lang; 5] = [Lang::En, Lang::Pl, Lang::De, Lang::Es, Lang::Fr];

    /// In the language itself, so that everyone finds their own.
    pub fn name(self) -> &'static str {
        ["ENGLISH", "POLSKI", "DEUTSCH", "ESPAÑOL", "FRANÇAIS"][self.index()]
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|l| *l == self).unwrap_or(0)
    }

    /// For the demo: `pl`, `de` …
    pub fn from_code(code: &str) -> Lang {
        ["en", "pl", "de", "es", "fr"].iter().position(|c| *c == code).map_or(Lang::En, |i| Self::ALL[i])
    }
}

static CURRENT: AtomicUsize = AtomicUsize::new(0);

pub fn set(lang: Lang) {
    CURRENT.store(lang.index(), Ordering::Relaxed);
}

/// The text in the chosen language.
pub fn t(english: &'static str) -> &'static str {
    translate(CURRENT.load(Ordering::Relaxed), english)
}

/// The same with values in place of `{}`.
pub fn tf(english: &'static str, values: &[&dyn Display]) -> String {
    fill(t(english), values)
}

fn fill(pattern: &str, values: &[&dyn Display]) -> String {
    let mut parts = pattern.split("{}");
    let mut out = parts.next().unwrap_or_default().to_string();
    for (part, value) in parts.zip(values) {
        out.push_str(&value.to_string());
        out.push_str(part);
    }
    out
}

fn translate(lang: usize, english: &'static str) -> &'static str {
    static INDEX: LazyLock<HashMap<&str, [&'static str; 4]>> = LazyLock::new(|| TEXTS.iter().copied().collect());
    if lang == 0 {
        return english;
    }
    INDEX.get(english).map_or(english, |texts| texts[lang - 1])
}

/// English, then Polish, German, Spanish and French.
#[rustfmt::skip]
const TEXTS: &[(&str, [&str; 4])] = &[
    // Navigation
    ("BACK", ["WRÓĆ", "ZURÜCK", "ATRÁS", "RETOUR"]),
    ("SETUP", ["USTAWIENIA", "EINRICHTUNG", "CONFIGURACIÓN", "RÉGLAGES"]),
    ("CHANNEL", ["KANAŁ", "KANAL", "CANAL", "CANAL"]),
    ("BUS", ["WYJŚCIE", "AUSGANG", "SALIDA", "SORTIE"]),
    ("MIXER SNAPSHOTS", ["SCENY MIKSERA", "SNAPSHOTS", "SNAPSHOTS", "SNAPSHOTS"]),
    ("ROUTING", ["ROUTING", "ROUTING", "RUTEO", "ROUTAGE"]),
    ("CONFIGURE INPUTS", ["USTAW WEJŚCIA", "EINGÄNGE", "ENTRADAS", "ENTRÉES"]),
    ("FX SETTINGS", ["EFEKTY", "EFFEKTE", "EFECTOS", "EFFETS"]),
    ("EQ OVERVIEW", ["PRZEGLĄD EQ", "EQ-ÜBERSICHT", "RESUMEN DE EQ", "VUE DES EQ"]),
    ("SENDS OVERVIEW", ["PRZEGLĄD WYSYŁEK", "SENDS-ÜBERSICHT", "RESUMEN DE ENVÍOS", "VUE DES DÉPARTS"]),
    ("MIXER SETTINGS", ["USTAWIENIA MIKSERA", "MIXER-EINSTELLUNGEN", "AJUSTES DE LA MESA", "RÉGLAGES DE LA TABLE"]),
    ("EFFECT 1", ["EFEKT 1", "EFFEKT 1", "EFECTO 1", "EFFET 1"]),
    ("EFFECT 2", ["EFEKT 2", "EFFEKT 2", "EFECTO 2", "EFFET 2"]),
    ("PHONES", ["SŁUCHAWKI", "KOPFHÖRER", "AURICULARES", "CASQUE"]),
    // Common buttons
    ("SAVE", ["ZAPISZ", "SPEICHERN", "GUARDAR", "ENREGISTRER"]),
    ("STORE", ["ZAPISZ", "SPEICHERN", "GUARDAR", "ENREGISTRER"]),
    ("LOAD", ["WCZYTAJ", "LADEN", "CARGAR", "CHARGER"]),
    ("RENAME", ["NAZWIJ", "UMBENENNEN", "RENOMBRAR", "RENOMMER"]),
    ("DELETE", ["USUŃ", "LÖSCHEN", "BORRAR", "EFFACER"]),
    ("CLOSE", ["ZAMKNIJ", "SCHLIESSEN", "CERRAR", "FERMER"]),
    ("OPEN", ["OTWÓRZ", "ÖFFNEN", "ABRIR", "OUVRIR"]),
    ("COPY", ["KOPIUJ", "KOPIEREN", "COPIAR", "COPIER"]),
    ("APPLY", ["USTAW", "SETZEN", "APLICAR", "APPLIQ."]),
    ("DOWNLOAD", ["POBIERZ", "LADEN", "DESCARGAR", "TÉLÉCHARGER"]),
    ("LATER", ["PÓŹNIEJ", "SPÄTER", "MÁS TARDE", "PLUS TARD"]),
    ("CLICK AGAIN", ["KLIKNIJ ZNÓW", "NOCHMAL", "OTRA VEZ", "ENCORE"]),
    ("AGAIN", ["JESZCZE", "NOCHMAL", "OTRA VEZ", "ENCORE"]),
    ("SURE?", ["NA PEWNO?", "SICHER?", "¿SEGURO?", "SÛR ?"]),
    ("OVERWRITE?", ["NADPISAĆ?", "ERSETZEN?", "¿REEMPLAZAR?", "REMPLACER ?"]),
    ("REPLACE MIX?", ["ZAMIENIĆ?", "ERSETZEN?", "¿REEMPLAZAR?", "REMPLACER ?"]),
    ("Name", ["Nazwa", "Name", "Nombre", "Nom"]),
    ("NAME", ["NAZWA", "NAME", "NOMBRE", "NOM"]),
    ("OFF", ["WYŁ.", "AUS", "NO", "NON"]),
    ("ON", ["WŁ.", "EIN", "SÍ", "OUI"]),
    // Mixer and top bar
    ("INACTIVE", ["NIEAKTYWNE", "INAKTIV", "INACTIVO", "INACTIF"]),
    ("Not synced with the mixer yet", ["Jeszcze nie zgrane z mikserem", "Noch nicht mit dem Mixer abgeglichen", "Aún sin sincronizar con la mesa", "Pas encore synchronisé avec la table"]),
    ("Open channel (gain, EQ, comp…)", ["Otwórz kanał (gain, EQ, kompresor…)", "Kanal öffnen (Gain, EQ, Kompressor…)", "Abrir canal (ganancia, EQ, compresor…)", "Ouvrir le canal (gain, EQ, compresseur…)"]),
    ("Open the effect settings", ["Otwórz ustawienia efektu", "Effekteinstellungen öffnen", "Abrir los ajustes del efecto", "Ouvrir les réglages de l'effet"]),
    ("Open EQ and limiter", ["Otwórz EQ i limiter", "EQ und Limiter öffnen", "Abrir EQ y limitador", "Ouvrir l'EQ et le limiteur"]),
    ("Pan {}", ["Panorama {}", "Panorama {}", "Panorama {}", "Panoramique {}"]),
    ("Balance {}", ["Balans {}", "Balance {}", "Balance {}", "Balance {}"]),
    ("Channel pan {} (same on every tab)", ["Panorama kanału {} (wspólna dla zakładek)", "Kanalpanorama {} (gleich auf jedem Reiter)", "Panorama del canal {} (igual en cada pestaña)", "Panoramique {} (identique sur chaque onglet)"]),
    ("SOLO mutes MAIN, MON1 and MON2, so that only the headphones play.", ["SOLO wycisza MAIN, MON1 i MON2, żeby grały tylko słuchawki.", "SOLO schaltet MAIN, MON1 und MON2 stumm, nur der Kopfhörer spielt.", "SOLO silencia MAIN, MON1 y MON2: solo suenan los auriculares.", "SOLO coupe MAIN, MON1 et MON2 : seul le casque joue."]),
    ("Mutes this effect on the channel, not the channel itself", ["Wycisza ten efekt na kanale, a nie cały kanał", "Schaltet diesen Effekt des Kanals stumm, nicht den Kanal", "Silencia este efecto en el canal, no el canal", "Coupe cet effet sur le canal, pas le canal"]),
    ("Lock the screen", ["Zablokuj ekran", "Bildschirm sperren", "Bloquear la pantalla", "Verrouiller l'écran"]),
    ("LOCKED · HOLD TO UNLOCK", ["BLOKADA · PRZYTRZYMAJ", "GESPERRT · HALTEN", "BLOQUEADO · MANTENER", "VERROUILLÉ · MAINTENIR"]),
    ("FLOW Console {} is available", ["Jest nowsza wersja: FLOW Console {}", "FLOW Console {} ist verfügbar", "FLOW Console {} está disponible", "FLOW Console {} est disponible"]),
    ("Bluetooth connected — click to disconnect", ["Bluetooth połączony — kliknij, aby rozłączyć", "Bluetooth verbunden — klicken zum Trennen", "Bluetooth conectado — clic para desconectar", "Bluetooth connecté — cliquer pour déconnecter"]),
    ("Scanning for FLOW 8 LE…", ["Szukam FLOW 8 LE…", "Suche FLOW 8 LE…", "Buscando FLOW 8 LE…", "Recherche de FLOW 8 LE…"]),
    ("Connecting to FLOW 8 LE…", ["Łączę z FLOW 8 LE…", "Verbinde mit FLOW 8 LE…", "Conectando con FLOW 8 LE…", "Connexion à FLOW 8 LE…"]),
    ("Authenticating…", ["Loguję się…", "Anmeldung…", "Autenticando…", "Authentification…"]),
    ("Waiting for PAIR APP on the mixer…", ["Czekam na PAIR APP w mikserze…", "Warte auf PAIR APP am Mixer…", "Esperando PAIR APP en la mesa…", "En attente de PAIR APP sur la table…"]),
    ("Bluetooth error — click to retry", ["Błąd Bluetooth — kliknij, aby ponowić", "Bluetooth-Fehler — klicken zum Wiederholen", "Error de Bluetooth — clic para reintentar", "Erreur Bluetooth — cliquer pour réessayer"]),
    ("Bluetooth disconnected — click to connect", ["Bluetooth rozłączony — kliknij, aby połączyć", "Bluetooth getrennt — klicken zum Verbinden", "Bluetooth desconectado — clic para conectar", "Bluetooth déconnecté — cliquer pour connecter"]),
    ("No Bluetooth adapter found", ["Brak Bluetooth w komputerze", "Kein Bluetooth-Adapter gefunden", "No hay adaptador Bluetooth", "Aucun adaptateur Bluetooth"]),
    // Stage
    ("EDIT", ["EDYTUJ", "ÄNDERN", "EDITAR", "MODIFIER"]),
    ("DONE", ["GOTOWE", "FERTIG", "LISTO", "TERMINÉ"]),
    ("OVERLAP", ["ZA BLISKO", "ZU NAH", "SOLAPADO", "TROP PRÈS"]),
    ("GRID ALIGN", ["WYRÓWNAJ", "AUSRICHTEN", "ALINEAR", "ALIGNER"]),
    ("DRAG ELEMENTS TO REARRANGE. TAP TO EDIT.", ["PRZECIĄGNIJ, ABY PRZESTAWIĆ. STUKNIJ, ABY EDYTOWAĆ.", "ZIEHEN ZUM ANORDNEN. TIPPEN ZUM BEARBEITEN.", "ARRASTRA PARA ORDENAR. TOCA PARA EDITAR.", "GLISSER POUR DÉPLACER. TOUCHER POUR MODIFIER."]),
    ("Tap here in time to set the tempo of FX 2", ["Stukaj tu w rytm, aby ustawić tempo FX 2", "Hier im Takt tippen, um das Tempo von FX 2 zu setzen", "Toca aquí al ritmo para fijar el tempo de FX 2", "Taper ici en rythme pour régler le tempo de FX 2"]),
    // Channel
    ("LOW CUT", ["LOW CUT", "LOW CUT", "LOW CUT", "COUPE-BAS"]),
    ("BALANCE", ["BALANS", "BALANCE", "BALANCE", "BALANCE"]),
    ("LEVEL", ["POZIOM", "PEGEL", "NIVEL", "NIVEAU"]),
    ("LEVEL MON1", ["POZIOM MON1", "PEGEL MON1", "NIVEL MON1", "NIVEAU MON1"]),
    ("LEVEL MON2", ["POZIOM MON2", "PEGEL MON2", "NIVEL MON2", "NIVEAU MON2"]),
    ("LEVEL FX1", ["POZIOM FX1", "PEGEL FX1", "NIVEL FX1", "NIVEAU FX1"]),
    ("LEVEL FX2", ["POZIOM FX2", "PEGEL FX2", "NIVEL FX2", "NIVEAU FX2"]),
    ("Ø PHASE", ["Ø FAZA", "Ø PHASE", "Ø FASE", "Ø PHASE"]),
    ("Double-click to toggle", ["Przełącza podwójne kliknięcie", "Doppelklick zum Umschalten", "Doble clic para cambiar", "Double-clic pour basculer"]),
    ("Turns the signal upside down, for example for the second microphone on a drum", ["Odwraca sygnał, na przykład przy drugim mikrofonie na bębnie", "Kehrt das Signal um, etwa für das zweite Mikrofon an einer Trommel", "Invierte la señal, por ejemplo para el segundo micrófono de un tambor", "Inverse le signal, par exemple pour le second micro d'un tambour"]),
    ("4 BAND EQ", ["EQ 4-PASMOWY", "4-BAND-EQ", "EQ 4 BANDAS", "EQ 4 BANDES"]),
    ("9 BAND EQ", ["EQ 9-PASMOWY", "9-BAND-EQ", "EQ 9 BANDAS", "EQ 9 BANDES"]),
    ("RESET EQ", ["ZERUJ EQ", "EQ RESET", "REINICIAR EQ", "RAZ EQ"]),
    ("Click to make band 1 a low cut, 20 to 600 Hz", ["Kliknij, aby pasmo 1 było low cutem, od 20 do 600 Hz", "Klicken macht Band 1 zum Low Cut, 20 bis 600 Hz", "Clic para que la banda 1 sea un low cut, de 20 a 600 Hz", "Cliquer pour faire de la bande 1 un coupe-bas, de 20 à 600 Hz"]),
    ("Band 1 is a low cut. Click to make it a normal band", ["Pasmo 1 jest low cutem. Kliknij, aby było zwykłym pasmem", "Band 1 ist ein Low Cut. Klicken macht es zum normalen Band", "La banda 1 es un low cut. Clic para que sea una banda normal", "La bande 1 est un coupe-bas. Cliquer pour en refaire une bande normale"]),
    ("Show the faders of MON1, MON2, FX1 and FX2 next to MAIN", ["Pokaż fadery MON1, MON2, FX1 i FX2 obok MAIN", "Fader von MON1, MON2, FX1 und FX2 neben MAIN zeigen", "Mostrar los faders de MON1, MON2, FX1 y FX2 junto a MAIN", "Afficher les faders de MON1, MON2, FX1 et FX2 à côté de MAIN"]),
    ("Hide MON1, MON2, FX1 and FX2", ["Schowaj MON1, MON2, FX1 i FX2", "MON1, MON2, FX1 und FX2 ausblenden", "Ocultar MON1, MON2, FX1 y FX2", "Masquer MON1, MON2, FX1 et FX2"]),
    ("RESET DELAY", ["ZERUJ OPÓŹN.", "DELAY RESET", "SIN RETARDO", "RAZ RETARD"]),
    ("PARAMETRIC", ["PARAMETR.", "PARAMETRISCH", "PARAMÉTRICO", "PARAMÉTRIQUE"]),
    ("Parametric EQ: drag the points to any frequency, wheel or handles for Q", ["EQ parametryczny: przeciągaj punkty na wybraną częstotliwość, kółko lub uchwyty zmieniają Q", "Parametrischer EQ: Punkte auf eine Frequenz ziehen, Mausrad oder Griffe für Q", "EQ paramétrico: arrastra los puntos a una frecuencia, rueda o asas para Q", "EQ paramétrique : glisser les points sur une fréquence, molette ou poignées pour Q"]),
    ("Drag a point: sideways the frequency, up and down the gain · wheel or handles: Q · double-click: 0 dB", ["Przeciągnij punkt: w bok częstotliwość, w górę i w dół głośność · kółko lub uchwyty: Q · dwuklik: 0 dB", "Punkt ziehen: seitlich Frequenz, auf und ab Pegel · Mausrad oder Griffe: Q · Doppelklick: 0 dB", "Arrastra un punto: a los lados frecuencia, arriba y abajo ganancia · rueda o asas: Q · doble clic: 0 dB", "Glisser un point : fréquence sur les côtés, gain de haut en bas · molette ou poignées : Q · double-clic : 0 dB"]),
    ("EQ IS ON", ["EQ WŁĄCZONY", "EQ IST EIN", "EQ ACTIVADO", "EQ ACTIF"]),
    ("EQ IS OFF", ["EQ WYŁĄCZONY", "EQ IST AUS", "EQ APAGADO", "EQ COUPÉ"]),
    ("Switches the EQ off and back on, to compare", ["Wyłącza EQ i włącza z powrotem, do porównania", "Schaltet den EQ zum Vergleich aus und wieder ein", "Apaga y enciende el EQ, para comparar", "Coupe et rétablit l'EQ, pour comparer"]),
    ("Drag a point to change a band · double-click resets it to 0 dB · click a number to switch the band off", ["Przeciągnij punkt, aby zmienić pasmo · podwójne kliknięcie zeruje · kliknięcie liczby wyłącza pasmo", "Punkt ziehen ändert ein Band · Doppelklick setzt es auf 0 dB · Klick auf die Zahl schaltet es aus", "Arrastra un punto para cambiar la banda · doble clic la pone a 0 dB · clic en el número la apaga", "Glisser un point règle la bande · double-clic la remet à 0 dB · clic sur le chiffre la coupe"]),
    ("DELAY", ["OPÓŹNIENIE", "DELAY", "RETARDO", "RETARD"]),
    ("MY SETTINGS…", ["MOJE USTAW…", "EIGENE WERTE…", "MIS AJUSTES…", "MES RÉGLAGES…"]),
    ("MY CHANNEL SETTINGS", ["MOJE USTAWIENIA KANAŁÓW", "EIGENE KANALEINSTELLUNGEN", "MIS AJUSTES DE CANAL", "MES RÉGLAGES DE CANAL"]),
    ("Nothing stored yet. Set up this channel, type a name and store it.", ["Nic tu jeszcze nie ma. Ustaw kanał, wpisz nazwę i zapisz.", "Noch nichts gespeichert. Kanal einstellen, Namen eingeben und speichern.", "Aún no hay nada. Ajusta el canal, escribe un nombre y guárdalo.", "Rien pour l'instant. Réglez le canal, donnez un nom et enregistrez."]),
    ("Gain, low cut, compressor and EQ. Fader, pan, 48 V and name stay as they are.", ["Gain, low cut, kompresor i EQ. Suwak, panorama, 48 V i nazwa zostają bez zmian.", "Gain, Low Cut, Kompressor und EQ. Fader, Panorama, 48 V und Name bleiben.", "Ganancia, low cut, compresor y EQ. Fader, panorama, 48 V y nombre no cambian.", "Gain, coupe-bas, compresseur et EQ. Fader, panoramique, 48 V et nom ne changent pas."]),
    ("Stored \"{}\".", ["Zapisano „{}”.", "„{}“ gespeichert.", "«{}» guardado.", "« {} » enregistré."]),
    ("Loaded \"{}\".", ["Wczytano „{}”.", "„{}“ geladen.", "«{}» cargado.", "« {} » chargé."]),
    ("Deleted \"{}\".", ["Usunięto „{}”.", "„{}“ gelöscht.", "«{}» borrado.", "« {} » effacé."]),
    // Effects
    ("PARAMETER 2", ["PARAMETR 2", "PARAMETER 2", "PARÁMETRO 2", "PARAMÈTRE 2"]),
    ("Preset", ["Program", "Preset", "Preset", "Preset"]),
    ("Level", ["Poziom", "Pegel", "Nivel", "Niveau"]),
    ("FX MUTE mutes both FX engines (FX 1 and FX 2).", ["FX MUTE wycisza oba efekty (FX 1 i FX 2).", "FX MUTE schaltet beide Effekte stumm (FX 1 und FX 2).", "FX MUTE silencia ambos efectos (FX 1 y FX 2).", "FX MUTE coupe les deux effets (FX 1 et FX 2)."]),
    ("Tap repeatedly to set FX2 tempo.\nOnly works with delay/echo presets (1-12).", ["Stukaj w rytm, aby ustawić tempo FX2.\nDziała tylko z delay i echo (1-12).", "Im Takt tippen, um das Tempo von FX2 zu setzen.\nNur für Delay und Echo (1-12).", "Toca al ritmo para fijar el tempo de FX2.\nSolo con delay y eco (1-12).", "Taper en rythme pour régler le tempo de FX2.\nSeulement pour delay et écho (1-12)."]),
    // Snapshots
    ("IN THE MIXER", ["W MIKSERZE", "IM MIXER", "EN LA MESA", "DANS LA TABLE"]),
    ("ON THIS COMPUTER", ["NA KOMPUTERZE", "AUF DEM COMPUTER", "EN EL ORDENADOR", "SUR L'ORDINATEUR"]),
    ("WHAT TO LOAD", ["CO WCZYTAĆ", "WAS LADEN", "QUÉ CARGAR", "QUOI CHARGER"]),
    ("CLICK AGAIN TO RESET", ["KLIKNIJ ZNÓW", "NOCHMAL KLICKEN", "PULSA OTRA VEZ", "CLIQUER ENCORE"]),
    ("{}  LAST LOADED", ["{}  OSTATNIO WCZYTANA", "{}  ZULETZT GELADEN", "{}  ÚLTIMO CARGADO", "{}  DERNIER CHARGÉ"]),
    ("Click a snapshot to load, save, rename or delete it.", ["Kliknij scenę, aby ją wczytać, zapisać, nazwać albo usunąć.", "Snapshot anklicken zum Laden, Speichern, Umbenennen oder Löschen.", "Haz clic en un snapshot para cargarlo, guardarlo, renombrarlo o borrarlo.", "Cliquer sur un snapshot pour le charger, l'enregistrer, le renommer ou l'effacer."]),
    ("SAVE MIX", ["ZAPISZ MIKS", "SPEICHERN", "GUARDAR", "ENREGISTRER"]),
    ("STORE MIX", ["ZAPISZ MIKS", "SPEICHERN", "GUARDAR", "ENREGISTRER"]),
    ("BY DATE", ["WG DATY", "DATUM", "FECHA", "DATE"]),
    ("IMPORT FILE…", ["DODAJ PLIK…", "DATEI LADEN…", "IMPORTAR…", "IMPORTER…"]),
    ("No snapshots on this computer yet. Type a name and store the present mix.", ["Na komputerze nie ma jeszcze scen. Wpisz nazwę i zapisz obecny miks.", "Noch keine Snapshots auf diesem Computer. Namen eingeben und den Mix speichern.", "Aún no hay snapshots en este ordenador. Escribe un nombre y guarda la mezcla.", "Aucun snapshot sur cet ordinateur. Donnez un nom et enregistrez le mix."]),
    ("Connection lost, the snapshot was not finished.", ["Połączenie zerwane, scena nie została dokończona.", "Verbindung verloren, der Snapshot wurde nicht beendet.", "Conexión perdida, el snapshot no se completó.", "Connexion perdue, le snapshot n'est pas terminé."]),
    ("Renamed to \"{}\".", ["Nowa nazwa: „{}”.", "Umbenannt in „{}“.", "Nuevo nombre: «{}».", "Nouveau nom : « {} »."]),
    ("Deleted from this computer.", ["Usunięto z komputera.", "Vom Computer gelöscht.", "Borrado de este ordenador.", "Effacé de cet ordinateur."]),
    ("Type a name for the snapshot first.", ["Najpierw wpisz nazwę sceny.", "Zuerst einen Namen eingeben.", "Primero escribe un nombre.", "Donnez d'abord un nom."]),
    ("Nothing is stored in the demo.", ["W wersji demo nic się nie zapisuje.", "In der Demo wird nichts gespeichert.", "En la demo no se guarda nada.", "Rien n'est enregistré dans la démo."]),
    ("Nothing is loaded in the demo.", ["W wersji demo nic się nie wczytuje.", "In der Demo wird nichts geladen.", "En la demo no se carga nada.", "Rien n'est chargé dans la démo."]),
    ("Reading the mixer…", ["Odczytuję mikser…", "Lese den Mixer…", "Leyendo la mesa…", "Lecture de la table…"]),
    ("Loading…", ["Wczytuję…", "Lade…", "Cargando…", "Chargement…"]),
    ("Loading… {} changes", ["Wczytuję… zmian: {}", "Lade… {} Änderungen", "Cargando… {} cambios", "Chargement… {} changements"]),
    ("Stored \"{}\" on this computer.", ["Zapisano „{}” na komputerze.", "„{}“ auf diesem Computer gespeichert.", "«{}» guardado en este ordenador.", "« {} » enregistré sur cet ordinateur."]),
    ("Snapshot loaded.", ["Scena wczytana.", "Snapshot geladen.", "Snapshot cargado.", "Snapshot chargé."]),
    ("Snapshot loaded, but the mixer kept {} of its own values.", ["Scena wczytana, ale mikser zostawił swoje wartości: {}.", "Snapshot geladen, aber der Mixer behielt {} eigene Werte.", "Snapshot cargado, pero la mesa conservó {} valores propios.", "Snapshot chargé, mais la table a gardé {} de ses valeurs."]),
    ("Added \"{}\".", ["Dodano „{}”.", "„{}“ hinzugefügt.", "«{}» añadido.", "« {} » ajouté."]),
    ("That did not work: {}", ["Nie udało się: {}", "Das hat nicht geklappt: {}", "No ha funcionado: {}", "Cela n'a pas marché : {}"]),
    // Routing
    ("Connect the mixer over Bluetooth to change these settings.", ["Połącz mikser przez Bluetooth, aby to zmieniać.", "Mixer per Bluetooth verbinden, um dies zu ändern.", "Conecta la mesa por Bluetooth para cambiar estos ajustes.", "Connectez la table en Bluetooth pour changer ces réglages."]),
    ("Source", ["Źródło", "Quelle", "Fuente", "Source"]),
    ("Taken from", ["Pobierane", "Abgriff", "Tomado de", "Prise"]),
    ("PRE FADER", ["PRZED SUWAKIEM", "VOR DEM FADER", "PRE FADER", "PRÉ-FADER"]),
    ("POST FADER", ["ZA SUWAKIEM", "NACH DEM FADER", "POST FADER", "POST-FADER"]),
    ("MONITOR OUT 1/2", ["WYJŚCIA MONITOR 1/2", "MONITORAUSGÄNGE 1/2", "SALIDAS MONITOR 1/2", "SORTIES MONITOR 1/2"]),
    ("Channels sent", ["Wysyłanie kanałów", "Kanäle senden", "Envío de canales", "Départ des canaux"]),
    ("Stereo link", ["Połączenie stereo", "Stereo-Kopplung", "Enlace estéreo", "Couplage stéréo"]),
    ("BT/USB CHANNEL", ["KANAŁ BT/USB", "KANAL BT/USB", "CANAL BT/USB", "CANAL BT/USB"]),
    ("BT/USB play", ["BT/USB gra", "BT/USB spielt", "BT/USB suena en", "BT/USB joue dans"]),
    ("MAIN MIX", ["W MAIN", "IM MAIN", "MAIN", "MAIN"]),
    ("PHONES ONLY", ["TYLKO SŁUCHAWKI", "NUR KOPFHÖRER", "SOLO AURICULARES", "CASQUE SEUL"]),
    ("USB AUDIO", ["DŹWIĘK USB", "USB-AUDIO", "AUDIO USB", "AUDIO USB"]),
    ("USB mode", ["Tryb USB", "USB-Modus", "Modo USB", "Mode USB"]),
    ("RECORDING", ["NAGRYWANIE", "AUFNAHME", "GRABACIÓN", "ENREGISTREMENT"]),
    ("Channel 5/6 plays", ["Kanał 5/6 gra", "Kanal 5/6 spielt", "El canal 5/6 toca", "Le canal 5/6 joue"]),
    ("Channel 7/8 plays", ["Kanał 7/8 gra", "Kanal 7/8 spielt", "El canal 7/8 toca", "Le canal 7/8 joue"]),
    ("INPUT 5/6", ["WEJŚCIE 5/6", "EINGANG 5/6", "ENTRADA 5/6", "ENTRÉE 5/6"]),
    ("INPUT 7/8", ["WEJŚCIE 7/8", "EINGANG 7/8", "ENTRADA 7/8", "ENTRÉE 7/8"]),
    ("Monitor out plays", ["Wyjście monitor gra", "Monitorausgang spielt", "La salida monitor toca", "La sortie monitor joue"]),
    ("EFFECTS TO", ["EFEKTY DO", "EFFEKTE NACH", "EFECTOS A", "EFFETS VERS"]),
    // Inputs
    ("MONO", ["MONO", "MONO", "MONO", "MONO"]),
    ("STEREO", ["STEREO", "STEREO", "ESTÉREO", "STÉRÉO"]),
    ("ACTIVE", ["AKTYWNE", "AKTIV", "ACTIVO", "ACTIF"]),
    ("Type", ["Rodzaj", "Art", "Tipo", "Type"]),
    ("Dynamic mic", ["Mikrofon dyn.", "Dyn. Mikrofon", "Micro dinámico", "Micro dyn."]),
    ("Condenser mic", ["Mikrofon poj.", "Kondensator", "Condensador", "Micro statique"]),
    ("Line instrument", ["Liniowe", "Line-Instrument", "Línea", "Ligne"]),
    ("Guitar / bass", ["Gitara / bas", "Gitarre / Bass", "Guitarra / bajo", "Guitare / basse"]),
    ("Acoustic guitar", ["Gitara akust.", "Akustikgitarre", "Guit. acústica", "Guit. acoust."]),
    ("Electric guitar", ["Gitara elektr.", "E-Gitarre", "Guit. eléctrica", "Guit. élect."]),
    ("Bass guitar", ["Gitara basowa", "E-Bass", "Bajo", "Basse"]),
    ("Vocal mic", ["Wokal", "Gesang", "Voz", "Voix"]),
    ("Bass drum", ["Stopa", "Bassdrum", "Bombo", "Grosse caisse"]),
    ("Keyboard", ["Klawisze", "Keyboard", "Teclado", "Clavier"]),
    ("Snare drum", ["Werbel", "Snare", "Caja", "Caisse claire"]),
    ("APPLY sets the gain, low cut, EQ, compressor and pan of the input to the preset's starting values. The condenser preset also switches on 48 V on inputs 1 and 2, every other preset switches it off.", ["USTAW daje wejściu startowe wartości: gain, low cut, EQ, kompresor i panorama. Mikrofon pojemnościowy włącza też 48 V na wejściach 1 i 2, każdy inny wybór je wyłącza.", "SETZEN stellt Gain, Low Cut, EQ, Kompressor und Panorama auf die Startwerte. „Kondensator“ schaltet an den Eingängen 1 und 2 auch 48 V ein, alles andere schaltet sie aus.", "APLICAR pone ganancia, low cut, EQ, compresor y panorama en los valores iniciales. «Condensador» enciende además 48 V en las entradas 1 y 2; los demás los apagan.", "APPLIQ. met gain, coupe-bas, EQ, compresseur et panoramique aux valeurs de départ. « Micro statique » active aussi le 48 V des entrées 1 et 2, les autres le coupent."]),
    ("STEREO PAIRS", ["PARY STEREO", "STEREOPAARE", "PARES ESTÉREO", "PAIRES STÉRÉO"]),
    ("Inputs 1 + 2", ["Wejścia 1 + 2", "Eingänge 1 + 2", "Entradas 1 + 2", "Entrées 1 + 2"]),
    ("Inputs 3 + 4", ["Wejścia 3 + 4", "Eingänge 3 + 4", "Entradas 3 + 4", "Entrées 3 + 4"]),
    ("SEPARATE", ["OSOBNO", "GETRENNT", "SEPARADAS", "SÉPARÉES"]),
    ("STEREO PAIR", ["PARA STEREO", "STEREOPAAR", "PAR ESTÉREO", "PAIRE STÉRÉO"]),
    ("In a pair the faders, MUTE, SOLO, gain, low cut, compressor and EQ of both inputs move together in this program. Pan stays separate: turn one input to the left and the other to the right.", ["W parze suwaki, MUTE, SOLO, gain, low cut, kompresor i EQ obu wejść ruszają się w tym programie razem. Panorama zostaje osobna: ustaw jedno wejście w lewo, a drugie w prawo.", "Im Paar bewegen sich Fader, MUTE, SOLO, Gain, Low Cut, Kompressor und EQ beider Eingänge in diesem Programm gemeinsam. Das Panorama bleibt getrennt: einen Eingang nach links, den anderen nach rechts drehen.", "En un par, los faders, MUTE, SOLO, ganancia, low cut, compresor y EQ de ambas entradas se mueven juntos en este programa. El panorama queda aparte: gira una entrada a la izquierda y la otra a la derecha.", "Dans une paire, faders, MUTE, SOLO, gain, coupe-bas, compresseur et EQ des deux entrées bougent ensemble dans ce programme. Le panoramique reste séparé : une entrée à gauche, l'autre à droite."]),
    // Preferences
    ("MIXER", ["MIKSER", "MIXER", "MESA", "TABLE"]),
    ("Mixer name", ["Nazwa miksera", "Name des Mixers", "Nombre de la mesa", "Nom de la table"]),
    ("Foot switch", ["Przełącznik nożny", "Fußschalter", "Pedal", "Pédale"]),
    ("SNAPSHOT UP / DOWN", ["SCENA + / −", "SNAPSHOT + / −", "SNAPSHOT + / −", "SNAPSHOT + / −"]),
    ("MAIN output level", ["Poziom wyjścia MAIN", "Ausgangspegel MAIN", "Nivel de salida MAIN", "Niveau de sortie MAIN"]),
    ("Monitor output level", ["Poziom wyjść monitor", "Ausgangspegel Monitor", "Nivel salida monitor", "Niveau sortie monitor"]),
    ("PROGRAM", ["PROGRAM", "PROGRAMM", "PROGRAMA", "PROGRAMME"]),
    ("Language", ["Język (Language)", "Sprache (Language)", "Idioma (Language)", "Langue (Language)"]),
    ("Mixer and app layers", ["Zakładki i mikser", "Ebenen: Mixer / App", "Capas mesa / programa", "Couches table / programme"]),
    ("INDEPENDENT", ["NIEZALEŻNE", "UNABHÄNGIG", "INDEPENDIENTES", "INDÉPENDANTES"]),
    ("LAYERS FOLLOW", ["RAZEM", "GEMEINSAM", "JUNTAS", "ENSEMBLE"]),
    ("Show decibels", ["Pokaż decybele", "Dezibel anzeigen", "Mostrar decibelios", "Afficher les décibels"]),
    ("Show MUTE and SOLO", ["Pokaż MUTE i SOLO", "MUTE und SOLO zeigen", "Mostrar MUTE y SOLO", "Afficher MUTE et SOLO"]),
    ("Finer sliders", ["Wolniejsze suwaki", "Feinere Fader", "Faders más finos", "Faders plus fins"]),
    ("Full parametric EQ", ["Pełny EQ parametryczny", "Vollparametrischer EQ", "EQ paramétrico completo", "EQ paramétrique complet"]),
    ("Turning knobs", ["Kręcenie gałkami", "Regler drehen", "Girar los mandos", "Tourner les boutons"]),
    ("UP / DOWN", ["GÓRA / DÓŁ", "AUF / AB", "ARRIBA / ABAJO", "HAUT / BAS"]),
    ("CIRCULAR", ["W KOŁO", "IM KREIS", "EN CÍRCULO", "EN CERCLE"]),
    ("Click on the tray icon", ["Klik w ikonę przy zegarze", "Klick auf das Symbol", "Clic en el icono", "Clic sur l'icône"]),
    ("OPENS THE PROGRAM", ["OTWIERA PROGRAM", "ÖFFNET PROGRAMM", "ABRE EL PROGRAMA", "OUVRE LE PROGRAMME"]),
    ("SHOWS FADERS", ["POKAZUJE FADERY", "ZEIGT FADER", "MUESTRA FADERS", "AFFICHE DES FADERS"]),
    ("WINDOW AND TRAY ICON", ["OKNO I IKONA PRZY ZEGARZE", "FENSTER UND SYMBOL", "VENTANA E ICONO", "FENÊTRE ET ICÔNE"]),
    ("Volume of the outputs", ["Głośność wyjść", "Lautstärke der Ausgänge", "Volumen de las salidas", "Volume des sorties"]),
    ("Pick any number of faders: the volume of an output, or how loud a channel is in MAIN, a monitor or an effect.", ["Zaznacz dowolnie wiele faderów: głośność wyjścia albo to, jak głośno kanał jest w MAIN, w monitorze lub w efekcie.", "Beliebig viele Fader wählen: die Lautstärke eines Ausgangs oder wie laut ein Kanal in MAIN, einem Monitor oder einem Effekt ist.", "Elige los faders que quieras: el volumen de una salida, o el nivel de un canal en MAIN, un monitor o un efecto.", "Choisissez autant de faders que voulu : le volume d'une sortie, ou le niveau d'un canal dans MAIN, un retour ou un effet."]),
    ("Height of these faders", ["Wysokość tych faderów", "Höhe dieser Fader", "Altura de estos faders", "Hauteur de ces faders"]),
    ("Closing the window", ["Zamknięcie okna", "Fenster schließen", "Al cerrar la ventana", "Fermeture de la fenêtre"]),
    ("EXITS", ["KOŃCZY PROGRAM", "BEENDET", "TERMINA", "QUITTE"]),
    ("HIDES TO TRAY", ["CHOWA KOŁO ZEGARA", "IN DEN INFOBEREICH", "OCULTA EN LA BANDEJA", "CACHE PRÈS DE L'HEURE"]),
    ("Look for new versions", ["Szukaj nowych wersji", "Neue Versionen suchen", "Buscar versiones nuevas", "Chercher les mises à jour"]),
    ("ONCE A DAY", ["RAZ DZIENNIE", "TÄGLICH", "UNA VEZ AL DÍA", "UNE FOIS PAR JOUR"]),
    ("Keep the screen on", ["Nie wygaszaj ekranu", "Bildschirm anlassen", "Pantalla encendida", "Garder l'écran allumé"]),
    ("Start with Windows", ["Start z Windows", "Mit Windows starten", "Iniciar con Windows", "Démarrer avec Windows"]),
    ("IN THE TRAY", ["KOŁO ZEGARA", "IM INFOBEREICH", "EN LA BANDEJA", "PRÈS DE L'HEURE"]),
    ("ABOUT", ["O PROGRAMIE", "ÜBER", "ACERCA DE", "À PROPOS"]),
    ("An unofficial desktop controller for the Behringer FLOW 8 mixer.", ["Nieoficjalny program do sterowania mikserem Behringer FLOW 8.", "Ein inoffizielles Steuerprogramm für den Mixer Behringer FLOW 8.", "Un controlador no oficial para la mesa Behringer FLOW 8.", "Un contrôleur non officiel pour la table Behringer FLOW 8."]),
    ("Version", ["Wersja", "Version", "Versión", "Version"]),
    ("{}  ·  looking for a newer one…", ["{}  ·  szukam nowszej…", "{}  ·  suche eine neuere…", "{}  ·  buscando una más nueva…", "{}  ·  recherche d'une plus récente…"]),
    ("{}  ·  up to date", ["{}  ·  najnowsza", "{}  ·  aktuell", "{}  ·  actualizada", "{}  ·  à jour"]),
    ("{}  ·  {} is available", ["{}  ·  jest nowsza: {}", "{}  ·  {} ist verfügbar", "{}  ·  {} está disponible", "{}  ·  {} est disponible"]),
    ("{}  ·  could not ask GitHub", ["{}  ·  nie udało się zapytać GitHuba", "{}  ·  GitHub nicht erreichbar", "{}  ·  no se pudo consultar GitHub", "{}  ·  GitHub injoignable"]),
    ("CHECK NOW", ["SPRAWDŹ", "PRÜFEN", "COMPROBAR", "VÉRIFIER"]),
    ("Author of this version", ["Autor tej wersji", "Autor dieser Version", "Autor de esta versión", "Auteur de cette version"]),
    ("Source code", ["Kod źródłowy", "Quellcode", "Código fuente", "Code source"]),
    ("Original author", ["Autor oryginału", "Ursprünglicher Autor", "Autor original", "Auteur d'origine"]),
    ("Original project", ["Oryginalny projekt", "Ursprüngliches Projekt", "Proyecto original", "Projet d'origine"]),
    ("License", ["Licencja", "Lizenz", "Licencia", "Licence"]),
    ("GNU GPLv3, no warranty", ["GNU GPLv3, bez gwarancji", "GNU GPLv3, ohne Gewähr", "GNU GPLv3, sin garantía", "GNU GPLv3, sans garantie"]),
    ("Manual", ["Instrukcja", "Anleitung", "Manual", "Manuel"]),
    ("LOG", ["DZIENNIK", "PROTOKOLL", "REGISTRO", "JOURNAL"]),
    ("SAVE FILE", ["DO PLIKU", "ALS DATEI", "A ARCHIVO", "EN FICHIER"]),
    ("Connected: Bluetooth", ["Połączony: Bluetooth", "Verbunden: Bluetooth", "Conectado: Bluetooth", "Connecté : Bluetooth"]),
    ("Connected: Bluetooth and USB", ["Połączony: Bluetooth i USB", "Verbunden: Bluetooth und USB", "Conectado: Bluetooth y USB", "Connecté : Bluetooth et USB"]),
    ("Connected: USB only", ["Połączony: tylko USB", "Verbunden: nur USB", "Conectado: solo USB", "Connecté : USB seul"]),
    ("Not connected", ["Niepołączony", "Nicht verbunden", "Sin conexión", "Non connecté"]),
    ("... ({} earlier entries omitted)", ["... (pominięte wcześniejsze wpisy: {})", "... ({} ältere Einträge ausgelassen)", "... ({} entradas anteriores omitidas)", "... ({} entrées précédentes omises)"]),
    ("{} · {} {} · {} entries", ["{} · {} {} · wpisy: {}", "{} · {} {} · {} Einträge", "{} · {} {} · {} entradas", "{} · {} {} · {} entrées"]),
    // Connecting
    ("Waiting for pairing{}", ["Czekam na parowanie{}", "Warte auf die Kopplung{}", "Esperando el emparejamiento{}", "En attente de l'appairage{}"]),
    ("Searching for FLOW 8{}", ["Szukam FLOW 8{}", "Suche FLOW 8{}", "Buscando FLOW 8{}", "Recherche de FLOW 8{}"]),
    ("Signing in to FLOW 8{}", ["Loguję się do FLOW 8{}", "Anmeldung am FLOW 8{}", "Accediendo a FLOW 8{}", "Identification sur FLOW 8{}"]),
    ("Connecting to FLOW 8{}", ["Łączę się z FLOW 8{}", "Verbinde mit FLOW 8{}", "Conectando con FLOW 8{}", "Connexion à FLOW 8{}"]),
    ("1.  On the FLOW 8, open the menu and turn on PAIR APP.", ["1.  W menu FLOW 8 włącz PAIR APP.", "1.  Am FLOW 8 das Menü öffnen und PAIR APP einschalten.", "1.  En el FLOW 8, abre el menú y activa PAIR APP.", "1.  Sur le FLOW 8, ouvrez le menu et activez PAIR APP."]),
    ("2.  Pairing finishes automatically (the mixer allows 60 s).", ["2.  Parowanie skończy się samo (mikser daje 60 s).", "2.  Die Kopplung läuft von selbst (der Mixer lässt 60 s Zeit).", "2.  El emparejamiento termina solo (la mesa da 60 s).", "2.  L'appairage se termine tout seul (la table laisse 60 s)."]),
    ("3.  This is needed once; the pairing is remembered.", ["3.  Wystarczy raz, parowanie zostaje zapamiętane.", "3.  Das ist nur einmal nötig; die Kopplung bleibt gespeichert.", "3.  Solo hace falta una vez; queda memorizado.", "3.  Une seule fois suffit ; l'appairage est mémorisé."]),
    ("Bluetooth is not available", ["Bluetooth jest niedostępny", "Bluetooth ist nicht verfügbar", "Bluetooth no está disponible", "Bluetooth n'est pas disponible"]),
    ("Turn on Bluetooth on this computer, then start the program again.", ["Włącz Bluetooth w komputerze i uruchom program jeszcze raz.", "Bluetooth am Computer einschalten und das Programm neu starten.", "Activa Bluetooth en este ordenador y vuelve a iniciar el programa.", "Activez le Bluetooth de l'ordinateur, puis relancez le programme."]),
    ("FLOW 8 not found over Bluetooth", ["Nie znaleziono FLOW 8 przez Bluetooth", "FLOW 8 über Bluetooth nicht gefunden", "No se encuentra FLOW 8 por Bluetooth", "FLOW 8 introuvable en Bluetooth"]),
    ("Check that the mixer is on and close to this computer,", ["Sprawdź, czy mikser jest włączony i blisko komputera", "Ist der Mixer eingeschaltet und in der Nähe", "Comprueba que la mesa esté encendida y cerca,", "Vérifiez que la table est allumée et proche,"]),
    ("and that the FLOW Mix app on your phone is closed.", ["i czy aplikacja FLOW Mix w telefonie jest zamknięta.", "und die App FLOW Mix auf dem Telefon geschlossen?", "y que la app FLOW Mix del teléfono esté cerrada.", "et que l'appli FLOW Mix du téléphone est fermée."]),
    ("The program keeps trying by itself.", ["Program sam próbuje dalej.", "Das Programm versucht es weiter.", "El programa sigue intentándolo solo.", "Le programme continue d'essayer tout seul."]),
    ("Make sure the mixer is on and the FLOW Mix app on your phone is closed.", ["Mikser musi być włączony, a aplikacja FLOW Mix w telefonie zamknięta.", "Der Mixer muss an und die App FLOW Mix auf dem Telefon geschlossen sein.", "La mesa debe estar encendida y la app FLOW Mix del teléfono cerrada.", "La table doit être allumée et l'appli FLOW Mix du téléphone fermée."]),
    ("FIRST TIME WITH THIS COMPUTER?", ["PIERWSZY RAZ NA TYM KOMPUTERZE?", "ZUM ERSTEN MAL MIT DIESEM COMPUTER?", "¿PRIMERA VEZ CON ESTE ORDENADOR?", "PREMIÈRE FOIS AVEC CET ORDINATEUR ?"]),
    ("Open the menu on the FLOW 8 and turn on PAIR APP.", ["Otwórz menu w FLOW 8 i włącz PAIR APP.", "Das Menü am FLOW 8 öffnen und PAIR APP einschalten.", "Abre el menú del FLOW 8 y activa PAIR APP.", "Ouvrez le menu du FLOW 8 et activez PAIR APP."]),
    ("The rest happens by itself. This is needed once.", ["Reszta zrobi się sama. Wystarczy raz.", "Der Rest geht von selbst. Nur einmal nötig.", "El resto se hace solo. Basta una vez.", "Le reste se fait tout seul. Une fois suffit."]),
    ("TRY NOW", ["SPRÓBUJ TERAZ", "JETZT VERSUCHEN", "INTENTAR AHORA", "ESSAYER"]),
    ("Skip: USB only, no meters", ["Pomiń: samo USB, bez mierników", "Überspringen: nur USB, ohne Pegel", "Omitir: solo USB, sin medidores", "Passer : USB seul, sans vumètres"]),
    ("Copy log", ["Kopiuj dziennik", "Protokoll kopieren", "Copiar registro", "Copier le journal"]),
    ("Save log", ["Zapisz dziennik", "Protokoll sichern", "Guardar registro", "Garder le journal"]),
    // The icon next to the clock
    ("Open FLOW Console", ["Otwórz FLOW Console", "FLOW Console öffnen", "Abrir FLOW Console", "Ouvrir FLOW Console"]),
    ("Exit", ["Zakończ", "Beenden", "Salir", "Quitter"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every string literal inside `call("…")` in the source.
    fn used(source: &str, call: &str) -> Vec<String> {
        let mut found = Vec::new();
        for (at, _) in source.match_indices(call) {
            if source[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let (mut text, mut chars) = (String::new(), source[at + call.len()..].chars());
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => match chars.next() {
                        Some('n') => text.push('\n'),
                        Some('u') => {
                            let code: String = chars.by_ref().skip(1).take_while(|c| *c != '}').collect();
                            text.push(char::from_u32(u32::from_str_radix(&code, 16).unwrap()).unwrap());
                        }
                        Some(other) => text.push(other),
                        None => {}
                    },
                    c => text.push(c),
                }
            }
            found.push(text);
        }
        found
    }

    fn sources() -> String {
        fn read(dir: std::path::PathBuf, out: &mut String) {
            for file in std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()) {
                if file.is_dir() {
                    read(file, out);
                } else if !file.ends_with("lang.rs") {
                    out.push_str(&std::fs::read_to_string(file).unwrap());
                }
            }
        }
        let mut out = String::new();
        read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
        out
    }

    #[test]
    fn every_text_is_translated_once_with_its_values() {
        let source = sources();
        let keys: Vec<&str> = TEXTS.iter().map(|(en, _)| *en).collect();
        let missing: Vec<_> = [used(&source, "t(\""), used(&source, "tf(\"")]
            .concat()
            .into_iter()
            .filter(|text| !keys.contains(&text.as_str()))
            .collect();
        assert!(missing.is_empty(), "not translated: {missing:#?}");
        let literals = used(&source, "\"");
        for (i, (english, texts)) in TEXTS.iter().enumerate() {
            assert!(!keys[..i].contains(english), "twice: {english}");
            assert!(literals.iter().any(|l| l == english) || source.contains(&format!("\"{english}\"")), "not used: {english}");
            for text in texts {
                assert_eq!(text.matches("{}").count(), english.matches("{}").count(), "{text}");
                assert!(!text.is_empty());
            }
        }
    }

    /// A text of the table written on a page without `t()` would stay English.
    #[test]
    fn no_page_forgets_to_translate() {
        for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src/view")).unwrap().flatten() {
            let source = std::fs::read_to_string(file.path()).unwrap();
            let source = source.split("#[cfg(test)]").next().unwrap();
            for (english, _) in TEXTS.iter().filter(|(en, _)| *en != "MIXER") {
                let literal = format!("\"{}\"", english.replace('\n', "\\n").replace('"', "\\\""));
                for (at, _) in source.match_indices(&literal) {
                    let call = source[..at].rsplit(|c: char| !(c.is_alphanumeric() || c == '_' || c == '(')).next().unwrap();
                    let call = call.trim_end_matches('(').rsplit('(').next().unwrap();
                    assert!(matches!(call, "t" | "tf"), "{:?}: {english}", file.file_name());
                }
            }
        }
    }

    #[test]
    fn languages_are_found_by_name_and_code() {
        assert_eq!(translate(Lang::Pl.index(), "BACK"), "WRÓĆ");
        assert_eq!(translate(Lang::En.index(), "BACK"), "BACK");
        assert_eq!(translate(Lang::Fr.index(), "MUTE"), "MUTE", "stays as on the mixer");
        assert_eq!(fill("a {} b {}", &[&1, &"x"]), "a 1 b x");
        assert_eq!(Lang::from_code("de").name(), "DEUTSCH");
        assert_eq!(serde_json::to_string(&Lang::Es).unwrap(), "\"es\"");
        let read = |s: &str| serde_json::from_str::<Lang>(s).unwrap();
        assert_eq!((read("\"fr\""), read("\"en\""), read("\"tlh\"")), (Lang::Fr, Lang::En, Lang::En));
    }
}
