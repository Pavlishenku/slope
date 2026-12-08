# slope

Calcul de stabilité des pentes en deux dimensions par l'équilibre limite (méthode des tranches),
avec un noyau en Rust, une API Python et une interface graphique.

> **Avertissement.** Ce logiciel est livré tel quel, sans garantie d'aucune sorte. Il n'est ni
> certifié ni validé par un tiers. Ses résultats ne remplacent pas le jugement d'un ingénieur
> qualifié et doivent être vérifiés avant tout usage. Il est utilisé sous la seule
> responsabilité de l'utilisateur.

## Contenu

| Dossier | Rôle |
|---|---|
| `crates/slope` | noyau de calcul, sans interface |
| `crates/slope-py`, `python/slope` | API Python |
| `graphique` | interface graphique |

## Fonctions

- Méthodes : Fellenius, Fellenius modifiée, Bishop simplifiée, Janbu, Spencer,
  Morgenstern-Price, méthode des perturbations.
- Surfaces : cercles, polylignes, recherches circulaires et non circulaires.
- Sols : Mohr-Coulomb, non drainé, loi puissance, Hoek-Brown, résistance anisotrope.
- Eau : nappes, lignes piézométriques, r_u, grilles de pressions, vidange rapide.
- Charges et renforcements : charges réparties et linéiques, clous, tirants, géosynthétiques,
  pieux.
- Séisme : méthode pseudo-statique, déplacement de Newmark.
- Coefficients partiels de l'EN 1997-1.
- Phasage, analyse probabiliste, études à plusieurs coupes, calcul 3D d'un talus extrudé,
  calcul à la rupture.

Chaque fonction a un domaine d'application limité. Le programme émet des diagnostics sur certaines
données hors de ce domaine ; leur absence ne garantit pas la validité d'un résultat.

## Construction

Interface (Rust 1.95 ou plus récent) :

```sh
cargo build --release -p slope-graphique
```

Module Python (Python 3.10 ou plus récent) :

```sh
pip install maturin
maturin build --release
```

Un exécutable Windows est joint à la version publiée.

## Licence

MIT, voir `LICENSE`. La police DejaVu Sans incluse dans `graphique/assets` relève de sa propre
licence (`graphique/assets/DejaVuSans-LICENSE.txt`).
