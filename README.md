# Barra Personalizador

Una barra de tareas flotante, de vidrio y adaptable para Windows. La original no se borra: se vuelve a ella con un clic.

- Apps ancladas y abiertas, que se reordenan arrastrándolas.
- Se coloca en cualquier borde de la pantalla y se le cambia el tamaño.
- Toma los colores de la ventana que tengas abierta.
- Idioma, wifi, volumen, batería, reloj y calendario.
- Si falla varias veces seguidas, devuelve la barra de Windows.

<img src="docs/img/colores.png" alt="La barra con tres ventanas distintas: toma los colores de cada una" width="100%">

La misma barra con tres ventanas distintas detrás. Los iconos en pixel art son de
[Personalizador](https://github.com/jArt352/personalizador); sin él, usa los de cada programa.

<img src="docs/img/configuracion.png" alt="Configuración: elegir barra, posición, tamaño y fondo adaptable" width="620">

## Instalar

1. Descarga **[Barra-Personalizador.exe](https://github.com/jArt352/barra-personalizador/releases/latest/download/Barra-Personalizador.exe)** y ábrelo.
2. Si Windows avisa de que no conoce el programa (no está firmado): **Más información → Ejecutar de todas formas**.
3. Acepta instalarla. No necesita permisos de administrador.

- **Cambiar de barra, posición o tamaño:** menú Inicio → **Configuración de la barra de tareas**.
- **Quitarla:** Configuración de Windows → **Aplicaciones instaladas**. Vuelve la barra de Windows.

Para Windows 10 y 11. De momento solo está probada en Windows 11 con una pantalla.

### Desde el código

Con [Rust](https://rustup.rs) instalado:

```powershell
powershell -ExecutionPolicy Bypass -File .\instalar.ps1
```

## Con otros programas

Funciona sola. Si además están instalados, aprovecha:

- **[Personalizador](https://github.com/jArt352/personalizador)**: usa los iconos que hayas puesto con él.
- **[VorzLetras](https://github.com/jArt352/vorzletras)**: añade un botón ♪ para mostrar y esconder el reproductor.
- **[VorzTokens](https://github.com/jArt352/vorztokens)**: añade un botón con tu uso de Claude, ChatGPT, Gemini y otras IA.

## Licencia

MIT
