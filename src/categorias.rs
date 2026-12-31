//! De qué tipo es cada app, por su nombre y por la carpeta del menú Inicio en la que está. Windows no lo dice.

use crate::buscador::llano;
use crate::Entrada;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Categoria {
    Internet,
    Trabajo,
    Crear,
    Ocio,
    Juegos,
    Programar,
    Sistema,
    Otras,
}

use Categoria::*;

/// En el orden en que se miran: gana la primera. Cada palabra vale si algo del nombre empieza por ella; con un espacio
/// detrás, solo si es entera.
const NOMBRES: [(Categoria, &str); 7] = [
    (Juegos, "steam|epic games|xbox|game bar|riot |league of legends|valorant|minecraft|roblox|battle.net|ubisoft|ea app|ea |origin |gog |rockstar|solitaire|solitario|genshin|fortnite|hoyoplay|playnite|retroarch|dolphin emulator|geforce now|chess|ajedrez|half-life|counter-strike|team fortress|dota|bluestacks|pro evolution|efootball|ea sports|call of duty|grand theft|euro truck|assassin"),
    (Programar, "visual studio|vs code|cursor |windsurf|github|git |gitkraken|sourcetree|docker|python|idle |anaconda|jupyter|node.js|terminal|powershell|windows powershell|android studio|intellij|pycharm|webstorm|phpstorm|rider |clion|unity|unreal|godot|postman|insomnia|mysql|pgadmin|postgres|dbeaver|mongodb|xampp|wamp|laragon|wsl|ubuntu|debian|sql server|arduino|eclipse|netbeans|sublime|notepad++|developer command|native tools|putty|winscp|filezilla|virtualbox|vmware|zed |dev home|antigravity|cross tools|navicat|java |configure java|about java|nvm |sql shell|cloud sdk|google cloud|termius|jetbrains|responsively|heidisql|warp |claude code"),
    (Crear, "photoshop|adobe photoshop|illustrator|premiere|after effects|lightroom|indesign|media encoder|creative cloud|adobe creative|adobe express|figma|canva|blender|gimp|inkscape|krita|paint|clipchamp|capcut|davinci|obs |obs studio|audacity|fl studio|ableton|cinema 4d|sketchup|autocad|autodesk|maya |3ds max|fusion|zbrush|coreldraw|corel|reaper|affinity|aseprite|clip studio|bandicam|filmora|vegas|handbrake|cura|3d builder|fontforge|opentoonz|rive |ultimaker|darktable|rawtherapee|inkpad"),
    (Ocio, "spotify|vlc|netflix|prime video|disney|hbo|max |youtube|twitch|crunchyroll|reproductor|media player|windows media|peliculas|movies|musica|music|apple tv|itunes|fotos|photos|camara|camera|kodi|plex|tidal|deezer|kindle|calibre|stremio|vorzletras"),
    (Trabajo, "word|excel|powerpoint|onenote|access |publisher|outlook|visio|project |microsoft 365|office|libreoffice|openoffice|acrobat|adobe acrobat|pdf|foxit|sumatra|notion|obsidian|evernote|calendar|to do|todoist|trello|asana|clickup|sticky notes|notas rapidas|google docs|google sheets|google slides|google drive|documentos de google|hojas de calculo|presentaciones|onedrive|dropbox|mega|copilot|claude|chatgpt|gemini|perplexity|power automate|power bi|wps |vorztokens|whiteboard|microsoft whiteboard|xmind|zotero|mendeley|spreadsheet|linear |escaner"),
    (Internet, "chrome|google chrome|brave|edge|firefox|opera|vivaldi|tor browser|arc |whatsapp|telegram|discord|slack|teams|zoom|skype|messenger|signal|mail|correo|thunderbird|instagram|facebook|tiktok|threads|linkedin|twitter|x |reddit|pinterest|qbittorrent|utorrent|bittorrent|anydesk|teamviewer|rustdesk|internet explorer|noticias|news|el tiempo|weather|mapas|maps|phone link|enlace movil"),
    (Sistema, "configuracion|settings|calculadora|calculator|reloj|clock|panel de control|control panel|administrador|administracion|explorador|file explorer|herramienta|recorte|snipping|bloc de notas|notepad|mapa de caracteres|lupa|narrador|teclado|seguridad|windows security|defender|winrar|7-zip|nvidia|amd |radeon|realtek|intel|lenovo|vantage|hp |dell|asus|acer|msi |logitech|razer|corsair|dts|dolby|servicios|editor del registro|monitor de|monitor |visor de eventos|liberador|desfragmentar|informacion del sistema|simbolo del sistema|command prompt|ejecutar|run |cpu-z|gpu-z|hwinfo|hwmonitor|crystaldisk|rufus|everything|powertoys|obtener ayuda|get help|sugerencias|tips|centro de opiniones|feedback hub|grabadora|sound recorder|personalizador|microsoft store|conexion a escritorio|asistencia rapida|quick assist|odbc|iniciador iscsi|programador de tareas|diagnostico|este equipo|windows tools|windhawk|lively|rainmeter|ccleaner|malwarebytes|avast|mcafee|geforce experience|canon|brother|epson|xppen|wacom|nahimic|tailscale|radmin|keytweak|wifi analyzer|centro de comentarios"),
];

/// Carpetas del menú Inicio que ya lo dicen.
const CARPETAS: [(Categoria, &str); 9] = [
    (Juegos, r"\steam\"),
    (Juegos, r"\epic games"),
    (Programar, r"\visual studio"),
    (Programar, r"\python"),
    (Programar, r"\windows kits"),
    (Sistema, r"\administrative tools"),
    (Sistema, r"\system tools"),
    (Sistema, r"\accessibility"),
    (Sistema, r"\accessories"),
];

impl Categoria {
    pub const TODAS: [Categoria; 8] = [Internet, Trabajo, Crear, Ocio, Juegos, Programar, Sistema, Otras];

    pub fn nombre(self) -> &'static str {
        match self {
            Internet => crate::di("Internet"),
            Trabajo => crate::di("Trabajo"),
            Crear => crate::di("Crear"),
            Ocio => crate::di("Ocio"),
            Juegos => crate::di("Juegos"),
            Programar => crate::di("Programar"),
            Sistema => crate::di("Sistema"),
            Otras => crate::di("Otras"),
        }
    }

    pub fn de(a: &Entrada) -> Self {
        let nombre = format!(" {} ", llano(&a.nombre));
        let por_nombre = NOMBRES.iter().find(|(_, v)| v.split('|').any(|p| nombre.match_indices(p).any(|(i, _)| nombre[..i].ends_with([' ', '(', '-']))));
        if let Some((c, _)) = por_nombre {
            return *c;
        }
        let ruta = llano(&a.ruta);
        CARPETAS.iter().find(|(_, p)| ruta.contains(p)).map_or(Otras, |c| c.0)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    #[ignore]
    fn las_de_este_equipo() {
        crate::win::iniciar_com_libre();
        let v = crate::apps_instaladas();
        for c in Categoria::TODAS {
            println!("{}: {:?}", c.nombre(), v.iter().filter(|a| Categoria::de(a) == c).map(|a| a.nombre.as_str()).collect::<Vec<_>>());
        }
    }

    #[test]
    fn cada_una_en_la_suya() {
        let de = |n: &str, r: &str| Categoria::de(&Entrada::nueva(n.into(), r.into()));
        for (n, c) in [
            ("Brave", Internet), ("Microsoft Edge", Internet), ("Microsoft Teams", Internet), ("WhatsApp", Internet), ("X", Internet),
            ("Word", Trabajo), ("Google Drive", Trabajo), ("Claude", Trabajo), ("Adobe Acrobat", Trabajo),
            ("Adobe Photoshop 2025", Crear), ("Paint 3D", Crear), ("Blender 4.2", Crear), ("OBS Studio (64bit)", Crear),
            ("Spotify", Ocio), ("Cámara", Ocio), ("VLC media player", Ocio),
            ("Steam", Juegos), ("Xbox Game Bar", Juegos), ("Unity Hub", Programar), ("Visual Studio Code", Programar), ("Git Bash", Programar),
            ("Símbolo del sistema", Sistema), ("Configuración", Sistema), ("Administrador de tareas", Sistema), ("7-Zip File Manager", Sistema),
            // Se parecen, pero no son.
            ("Accesorios raros", Otras), ("Maxim", Otras), ("Digital", Otras), ("Password Box", Otras), ("Half-Life 2", Juegos), ("JavaScript cosas", Otras), ("", Otras),
        ] {
            assert_eq!(de(n, "x.lnk"), c, "{n}");
        }
        assert_eq!(de("Un Juego", r"C:\Start Menu\Programs\Steam\Un Juego.url"), Juegos);
        assert_eq!(de("Cosa", r"C:\Start Menu\Programs\Accessories\Cosa.lnk"), Sistema);
    }
}
