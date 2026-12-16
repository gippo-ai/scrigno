# SCRIGNO - BRAND KIT v2.4

## Cosa e stato corretto

- Simbolo centrato e geometria del contenitore e lucchetto integrato: asse di lucchetto / shackle / keyhole **x=300** in uno spazio **600x600**.
- Varianti navy e white monocromatiche: un solo inchiostro, con foro della chiave **realmente trasparente**.
- Le versioni gradient, mono, favicon, icone e layout sono derivate dallo stesso disegno vettoriale.
- SVG vettoriali nativi: nessuna immagine raster incorporata. Logotipo tracciato, non soggetto a font mancanti.

## Cartelle

logo/svg: loghi SVG, chiaro/scuro, orizzontale/verticale, mono; fonte primaria

logo/png: esportazioni trasparenti in alta risoluzione

app-icon: icone 256/512/1024 px, PWA, Apple touch, Android adaptive

favicon: icone piccole e favicon.ico

tokens: JSON e CSS per design system

guidelines: PDF di linee guida, 11 pagine

previews: brandboard e confronto di allineamento

source: raster approvato e immagine del precedente brandboard come riferimenti

## Utilizzo

Su chiaro: `scrigno-horizontal-light.svg`, `scrigno-vertical-light.svg`. Su scuro: rispettive versioni `-dark.svg`. Per una stampa a un colore usare le versioni `-monochrome-navy.svg` o `-monochrome-white.svg`.

**Importante:** il simbolo vettoriale e stato ricostruito per essere matematicamente allineato e coerente con il riferimento, non e una vettorializzazione pixel-identica dell'immagine raster originaria.

mockups: concept app desktop, mobile e landing, costruiti usando il master 2.4.

## Correzione v2.4 - incasso del lucchetto e scritta

Il lucchetto e disegnato all'interno dell'apertura: il bordo frontale dello scrigno e renderizzato sopra la parte inferiore del lucchetto. La versione monocromatica usa una leggera riduzione ottica del lucchetto per preservarne lo spazio negativo e la leggibilita, senza alterare l'asse verticale.

Il wordmark e un tracciato vettoriale derivato dai glifi di Inter SemiBold, con margini per prevenire il clipping. Esportazioni PNG con sfondo trasparente. Il riferimento originale resta un raster: la ricostruzione vettoriale e fedele al concept, ma non identica pixel per pixel.

## Nota sulla fedelta al riferimento

Il master SVG e una ricostruzione vettoriale fedele alla composizione approvata, non una conversione pixel-identica. Il lucchetto e centrato e ritagliato all'interno della cavita, con il bordo anteriore sopra; le varianti del logotipo hanno margini anti-clipping verificati.
