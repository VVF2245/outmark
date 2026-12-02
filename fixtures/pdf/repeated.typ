// Synthetic report of ten pages with an address and a signature stamp on every page, set
// higher than a normal footer: above the bottom 12 % of the page. All the data is invented.
#let stamp = context {
  set text(size: 7pt)
  let row(..cells) = grid(columns: (6cm, 5cm, 5cm), ..cells)
  place(bottom + left, dx: 2.5cm, dy: -150pt)[Oficina de Ejemplo. Calle Inventada, 12. Villa Ficticia.]
  place(bottom + left, dx: 2.5cm, dy: -140pt)[Documento de muestra con el registro 2024 / 317]
  place(
    bottom + left,
    dx: 2.5cm,
    dy: -122pt,
    row[PERSONA FIRMANTE][01/02/2024 10:20:30][PÁGINA: #counter(page).display() / #counter(page).final().first()],
  )
  place(bottom + left, dx: 2.5cm, dy: -112pt, row[VERIFICACIÓN][ABC123DEF456][ejemplo.invalid/verificar])
}
#set page(paper: "a4", margin: (x: 2.5cm, top: 2.5cm, bottom: 7cm), foreground: stamp)
#set text(font: "Libertinus Serif", size: 11pt, lang: "es")

#let temas = (
  ("biblioteca", 120),
  ("jardín", 85),
  ("archivo", 300),
  ("museo", 47),
  ("teatro", 912),
  ("mercado", 64),
  ("puerto", 530),
  ("taller", 18),
  ("observatorio", 275),
  ("estación", 701),
)

#for (i, (lugar, importe)) in temas.enumerate() {
  if i > 0 { pagebreak() }
  [
    Este apartado describe el estado de #lugar y las tareas previstas para el próximo
    curso. El equipo de #lugar revisará el calendario antes de empezar los trabajos y
    anotará los cambios que hagan falta.
  ]
  // the same place on every page, with an amount that changes: this is content
  place(top + left, dy: 8cm)[Total del presupuesto: #importe euros]
}
