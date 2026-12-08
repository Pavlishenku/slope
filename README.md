# slope

Calcul de stabilité des pentes en 2-D par l'équilibre limite (méthode des tranches) : noyau Rust,
API Python, interface graphique.

> Logiciel livré tel quel, sans garantie. Les résultats doivent être vérifiés par un ingénieur
> qualifié.

## Windows

Exécutable autonome :
[slope-graphique.exe](https://github.com/Pavlishenku/slope/releases/latest/download/slope-graphique.exe)

## Construction

```sh
cargo build --release -p slope-graphique
maturin build --release
```

## Licence

MIT. Police DejaVu Sans : `graphique/assets/DejaVuSans-LICENSE.txt`.
