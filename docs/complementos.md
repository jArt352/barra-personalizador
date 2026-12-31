# Crear un complemento

Un complemento es un widget para el escritorio hecho por cualquier persona. Es **un archivo de texto** (JSON) que acaba en
`.vorzwidget` y dice qué dibujar y con qué datos. No lleva ningún programa dentro: quien lo añade no ejecuta nada ajeno.

Para añadir uno: **Configuración → Complementos → Añadir desde un archivo** o **desde un enlace**. Antes de añadirlo se ve
cómo queda, de quién es, a qué dirección de internet pregunta y qué datos enseña.

## El más pequeño

```json
{
  "formato": 1,
  "id": "mi-primer-widget",
  "nombre": "Mi primer widget",
  "autor": "Tu nombre",
  "version": "1.0",
  "detalle": "La hora y lo que trabaja el equipo",
  "tam": [240, 96],
  "piezas": [
    {"tipo": "texto", "en": [20, 16], "texto": "{hora | 00}:{minuto | 00}", "tam": 30, "letra": "titular"},
    {"tipo": "texto", "en": [20, 54], "texto": "Procesador: {procesador | 0} %", "tam": 12, "color": "suave"},
    {"tipo": "barra", "en": [20, 76], "tam": [200, 6], "valor": "procesador"}
  ]
}
```

Guárdalo como `mi-primer-widget.vorzwidget` y añádelo. Si algo está mal, la configuración dice en qué pieza y por qué. Al
cambiar el archivo, vuelve a añadirlo: sustituye al anterior si tiene el mismo `id`.

Hay más en la carpeta [`complementos`](complementos); [`todas-las-piezas`](complementos/todas-las-piezas.vorzwidget) tiene
una de cada.

## El archivo

| Campo | Qué es |
| --- | --- |
| `formato` | Siempre `1`. |
| `id` | Su nombre único: de 5 a 40 letras minúsculas sin tilde, números o guiones. |
| `nombre`, `detalle`, `autor`, `version` | Lo que se lee al añadirlo. Solo el nombre es obligatorio. |
| `web` | Tu página, con `https://`. |
| `icono` | El código de un dibujo de [Segoe Fluent Icons](https://learn.microsoft.com/windows/apps/design/style/segoe-fluent-icons-font), como `e787`. |
| `tam` | Ancho y alto: de 60 × 32 a 700 × 500. Quien lo usa lo agranda sin que se vea borroso. |
| `suelto` | `true` para que empiece sin caja, sobre el fondo de pantalla. |
| `pide` | Un dato que escribe quien lo usa: `{"nombre": "Ciudad", "valor": "Lima"}`. Se lee con `{texto}`. |
| `datos` | De dónde salen los datos de internet. Más abajo. |
| `abre` | La página que se abre al pulsar el widget. |
| `idiomas` | Traducciones: `{"en": {"Faltan": "Only"}}`. La clave es el texto tal como está en el archivo. Códigos: `en`, `pt`, `fr`, `de`, `it`. |
| `piezas` | Lo que se dibuja, en orden: la última queda encima. Hasta 150. |

El archivo ocupa como mucho 768 KB.

## Las piezas

Todas llevan `tipo` y `en`, el punto `[x, y]` desde la esquina de arriba a la izquierda.

| `tipo` | Campos | Dónde queda `en` |
| --- | --- | --- |
| `texto` | `texto`, `tam`, `letra` (`normal`, `fuerte`, `titular`), `alinea` (`izquierda`, `centro`, `derecha`), `ancho`, `lineas`, `encoge` | Arriba, en el lado al que se alinea |
| `barra` | `tam` `[ancho, alto]`, `valor` de 0 a 100, `fondo`, `radio`. Si es más alta que ancha, crece hacia arriba | Esquina |
| `anillo` | `radio`, `grosor`, `valor` de 0 a 100, `fondo` | Centro |
| `grafica` | `tam`, `valores`, `forma` (`linea`, `barras`), `grosor` | Esquina |
| `caja` | `tam`, `radio` | Esquina |
| `circulo` | `radio` | Centro |
| `raya` | `hasta` `[x, y]`, `grosor` | Un extremo |
| `icono` | `icono`, `tam` | Centro |
| `imagen` | `tam`, `radio`, `imagen`: `portada` (la canción), `cielo` (el tiempo) o un PNG o JPEG en base 64 | Esquina |

Y cualquiera puede llevar:

- `color`: `texto`, `suave`, `acento`, `sobre acento`, `capa` o uno fijo como `"#5ad1a0"`. Los que tienen nombre siguen el
  tema de quien lo usa: mejor que uno fijo.
- `opacidad`: de 0 a 1.
- `si`: solo se dibuja si se cumple, como `"musica.sonando"` o `"bateria < 20"`.
- `abre`: una página, al pulsarla. Empieza por `https://`, o es un dato que lo haga.
- `hace`: `pausa`, `siguiente` o `anterior`, para la canción que suena.

## Los datos

En un texto van entre llaves: `{hora}`. En `valor`, `valores` y `si`, sin ellas: `procesador`.

| Dato | Qué da |
| --- | --- |
| `hora`, `hora12`, `minuto`, `segundo` | Con `segundo` se dibuja cada segundo: úsalo solo si hace falta |
| `dia`, `mes`, `año`, `dia_semana`, `nombre_mes` | Los dos últimos, en letras y en el idioma de quien lo usa |
| `avance_dia`, `avance_mes`, `avance_año` | De 0 a 100 |
| `procesador`, `memoria`, `disco` | De 0 a 100 |
| `memoria_gb`, `memoria_total`, `disco_gb`, `disco_total` | En GB |
| `bateria` | De 0 a 100; sin batería, no hay dato |
| `musica.titulo`, `musica.artista`, `musica.album`, `musica.sonando`, `musica.avance`, `musica.segundos`, `musica.duracion` | Lo que suena en Windows |
| `tiempo.grados`, `tiempo.sensacion`, `tiempo.humedad`, `tiempo.viento`, `tiempo.max`, `tiempo.min`, `tiempo.lluvia`, `tiempo.estado`, `tiempo.ciudad` | El tiempo de la ciudad elegida en la barra |
| `texto` | Lo que escribe quien lo usa |
| `idioma` | `es`, `en`… |
| `datos…` | Lo que llega de internet |

Cuando un dato aún no está, se escribe «—».

**Cuentas:** `+ - * / %`, paréntesis, comparaciones (`<`, `>`, `<=`, `>=`, `=`, `!=`), `!` para negar y
`si ? esto : lo otro`. Los textos van entre comillas simples: `{musica.sonando ? 'Sonando' : 'En pausa'}`.

**Funciones:** `dias('2027-12-25')` son los días que faltan; `fecha(-30)`, la fecha de hace 30 días; `parte(texto, 0)`, el
primer trozo de `USD/PEN`; `min(a, b)`, `max(a, b)`; `falta(dato)` es 1 si no lo hay.

**Formato**, tras una barra vertical: un número son los decimales (`{datos.precio | 2}`), `00` pone el cero delante, `+`
añade el signo, y `mayúsculas` o `minúsculas`. Se pueden juntar: `{cambio | 1 | +}`. Para escribir una llave, ponla dos
veces: `{{`.

## Datos de internet

```json
"datos": {
  "url": "https://api.github.com/repos/{texto}",
  "cada": 60,
  "muestra": {"stargazers_count": 128}
}
```

- `url` devuelve JSON. Empieza por `https://` y el nombre completo del sitio, y solo puede llevar `texto`, `idioma`, `dia`,
  `mes`, `año` y las funciones. Ni la canción, ni la ciudad, ni nada del equipo se puede mandar.
- `cada` va en minutos, 30 si no se dice y 1 como poco. Pregunta lo menos posible: respeta los límites del servicio que uses.
- `muestra` es una respuesta de ejemplo. Con ella se ve cómo queda antes de añadirlo, sin preguntar a nadie.

La respuesta se recorre con puntos: `{datos.stargazers_count}`, `{datos.0.rate}` (el primero de una lista),
`{datos.ultimo.rate}`, `{datos.cuantos}`. Si un nombre lleva guiones o espacios, entre comillas simples:
`{datos.'precio-final'}`. Para una gráfica, `*` los toma todos: `"valores": "datos.*.rate"`.

No sirven las direcciones que mandan a otra, las de la red de casa, las que piden una clave, ni las respuestas de más de 1 MB.
No pongas claves tuyas en el archivo: cualquiera que lo tenga las puede leer.

## Compartirlo

Súbelo a GitHub o a cualquier sitio y pasa el enlace del archivo. Vale el de la página de GitHub
(`https://github.com/…/blob/main/mi-widget.vorzwidget`).

Las plantillas que se comparten desde la barra no llevan los complementos: cada quien decide cuáles añade.
