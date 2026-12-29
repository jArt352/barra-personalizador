# Barra Personalizador

Una barra de tareas flotante, de vidrio y adaptable para Windows. La original no se borra: se vuelve a ella con un clic.

- Lanzador con buscador: apps, cuentas, ajustes de Windows, apagar o reiniciar.
- Apps ancladas y abiertas, que se reordenan arrastrándolas.
- Miniaturas en vivo de las ventanas abiertas al pasar el ratón por un icono.
- Se coloca en cualquier borde de cualquiera de tus pantallas y se le cambia el tamaño.
- Continúa los colores de la ventana que tenga al lado, sin que se note el límite.
- Toma el color de tu fondo de pantalla, el mismo que [VorzLetras](https://github.com/jArt352/vorzletras) y [VorzTokens](https://github.com/jArt352/vorztokens). Se puede apagar.
- Idioma, wifi, volumen, batería, reloj y calendario.
- Ligera: unos 23 MB de memoria, y solo se redibuja cuando algo cambia.
- Se actualiza sola y te cuenta lo que trae cada versión.
- Si falla varias veces seguidas, o la cierras, devuelve la barra de Windows.

<img src="docs/img/colores.png" alt="La barra con tres ventanas distintas: toma los colores de cada una" width="100%">

La misma barra con tres ventanas distintas detrás. Los iconos en pixel art son de
[Personalizador](https://github.com/jArt352/personalizador); sin él, usa los de cada programa.

<img src="docs/img/configuracion.png" alt="Configuración: elegir barra, posición, tamaño y fondo adaptable" width="620">

<img src="docs/img/fondo.png" alt="La misma ventana con cuatro fondos de pantalla: azul, lila, verde y naranja" width="100%">

El color sale de tu fondo de pantalla y cambia con él.

## Lanzador

<img src="docs/img/lanzador.png" alt="El lanzador: al escribir «spotify» sale la app" width="620">

Se abre con la **tecla Windows**, con el botón de los cuatro cuadros o con **Windows + Alt + Espacio**. Escribe y pulsa Intro:

- **Una app:** basta con parte del nombre, las iniciales («vsc») o algo parecido («sptfy»). Las que más usas salen antes.
- **Una cuenta:** `12*(3+4)`, `15% de 80`, `2^10`. Intro copia el resultado.
- **Una orden:** apagar, reiniciar, suspender, bloquear, silenciar, wifi, descargas… Las que cierran todo piden Intro dos veces.
- **Lo demás:** abre la página o lo busca en Google. Solo sale a internet si lo eliges.

Con clic derecho en el botón eliges si él y la tecla Windows abren el lanzador o el menú Inicio de Windows, y se cambia
el atajo. Windows + E, Windows + D y las demás combinaciones siguen igual.

Para reconocer la tecla Windows, la barra ve pasar las pulsaciones del teclado. Solo mira si se ha pulsado esa tecla sola: no
guarda ni envía ninguna. Con el menú Inicio elegido no escucha nada.

## Instalar

1. Descarga **[Barra-Personalizador.exe](https://github.com/jArt352/barra-personalizador/releases/latest/download/Barra-Personalizador.exe)** y ábrelo.
2. Si Windows avisa de que no conoce el programa (no está firmado): **Más información → Ejecutar de todas formas**.
3. Acepta instalarla. No necesita permisos de administrador.

- **Cambiar de barra, pantalla, posición o tamaño:** menú Inicio → **Configuración de la barra de tareas**.
- **Actualizarla:** se hace sola. Mira si hay versión nueva al abrirse y cada 6 horas, y la instala cuando llevas un
  minuto sin tocar el equipo. Se apaga en la configuración. De la 0.1.2 o anterior hay que pasar a mano una vez.
- **Que no arranque con Windows:** elige la barra de Windows en su configuración. También está en Configuración →
  Aplicaciones → **Inicio**.
- **Quitarla:** Configuración de Windows → **Aplicaciones instaladas**. Vuelve la barra de Windows.

Para Windows 10 y 11. De momento solo está probada en Windows 11, con una y con dos pantallas.

Para actualizarse consulta la página de este repositorio en GitHub y descarga de ahí el programa. Antes de instalarlo
comprueba que el archivo coincide con la huella SHA-256 que publica GitHub. Si apagas la opción, solo se conecta cuando instalas un complemento.

### Desde el código

Con [Rust](https://rustup.rs) instalado:

```powershell
powershell -ExecutionPolicy Bypass -File .\instalar.ps1
```

## Con otros programas

Funciona sola. Los demás programas de Vorz se instalan con un clic desde su configuración, en la pestaña
**Complementos**: cada uno se descarga de su página de GitHub y se comprueba igual. Si están, la barra los aprovecha:

- **[Personalizador](https://github.com/jArt352/personalizador)**: usa los iconos que hayas puesto con él. Se abre desde el menú Inicio y se quita en la misma pestaña.
- **[VorzLetras](https://github.com/jArt352/vorzletras)**: añade un botón ♪ para mostrar y esconder el reproductor.
- **[VorzTokens](https://github.com/jArt352/vorztokens)**: añade un botón con tu uso de Claude, ChatGPT, Gemini y otras IA.

## Licencia

MIT. La carpeta `ligero` incluye código derivado de [eframe](https://github.com/emilk/egui), de Emil Ernerfeldt (MIT o Apache-2.0).

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/img/vorz-oscuro.svg">
  <img src="docs/img/vorz-claro.svg" alt="Vorz" width="150">
</picture>

Barra Personalizador es un programa de **Vorz**.
