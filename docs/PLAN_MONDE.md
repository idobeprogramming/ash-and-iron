# Ash & Iron — Refonte complète du monde

> Plan de design et d'implémentation. Objectif : remplacer le monde actuel (32 zones faites de
> `WalkSurface` plates et de `WallAabb` empilés, 440 m × 490 m) par un vrai monde ouvert façon
> Elden Ring : terrain sculpté continu, paysages lisibles de loin, villes vivantes, tavernes,
> et des dizaines de dungeons verticaux et immersifs.

---

## 0. Ce qui ne va pas aujourd'hui, et le principe de la refonte

| Problème actuel | Cause dans le code | Réponse de la refonte |
|---|---|---|
| Tout « fait rectangle » | Les zones sont bâties avec `WalkSurface::flat`, `ramp_x/ramp_z` et `build_wall_block` alignés sur les axes | Le sol extérieur devient **100 % `TerrainPatch`** sculpté (fbm + masques peints). Les bâtiments utilisent les kits courbes de `mesh_curves.rs` (`build_gothic_vault_bay`, `build_cylindrical_wall_ring`, `build_curved_staircase`, `build_cavern_tube`…) et des colliders `WallObb`/`WallCylinder` orientés. Aucun mur aligné sur la grille du monde sauf choix délibéré. |
| Le monde est petit et dense | 440 × 490 m, zones collées | Monde de **2 048 m × 2 048 m** (4 km²) découpé en tuiles de 128 m, avec streaming. |
| Pas de « grand paysage » | Pas de silhouettes lointaines, pas de point de repère | Un repère central visible de partout (**l'Aiguille de Fer**), chaînes de montagnes en LOD permanent, rivières, lac, falaises. |
| `world3d.rs` fait 7 243 lignes | Tout est codé en dur dans un seul builder | Un module `world/` découpé par région + des **descriptions de dungeons sous forme de données** (salles, liaisons, pièges). |

**Règle de design n°1 — « Ce que tu vois, tu peux y aller. »** Chaque château, tour ou
volcan visible depuis le sommet du départ doit être atteignable.

**Règle n°2 — Le monde se lit par silhouettes.** Chaque région a une couleur dominante, une
forme d'horizon et un repère vertical unique (tour, arbre, cratère, glacier).

**Règle n°3 — Les dungeons se replient sur eux-mêmes.** Chaque dungeon majeur a au moins
deux raccourcis qui ramènent à son entrée ou à son tombeau.

---

## 1. Vue d'ensemble de la carte

Repère : Nord en haut. 1 caractère ≈ 32 m. Le monde est centré sur l'Aiguille de Fer.

```
                                N
 ┌────────────────────────────────────────────────────────────────┐
 │▲▲▲▲▲▲▲▲▲▲▲▲▲▲▲▲▲▲▲▲  MONT HIÉMAL  ▲▲▲▲▲▲▲▲▲▲▲▲▲▲ ❄ ❄ ❄ ❄ ❄ ❄ ❄ │
 │▲▲▲▲▲▲▲▲▲▲▲▲▲▲▲▲▲▲  [PANTHÉON] ★  ▲▲▲▲▲▲▲▲▲▲▲▲▲ ❄ TOUNDRA DU ❄ ❄│
 │▲▲▲▲▲▲▲▲  Monastère de Hautcol ⌂  ▲▲▲▲▲▲▲▲▲▲▲ ❄ ❄ CROC-DE-GIVRE ❄│
 │▲▲▲▲▲▲▲   Fort de la Passe ♜      ▲▲▲▲▲▲▲▲▲  ❄  ❄ ❄ ❄ ❄ ❄ ❄ ❄ ❄ │
 │ ♣♣♣♣♣♣♣♣♣♣    ╲ col des Pèlerins            ❄ CITADELLE DE GIVRE ♜│
 │ ♣♣ BOIS ♣♣♣♣♣♣  ╲                           ❄ (dans le glacier) ❄ │
 │ ♣♣ MURMURANTS ♣♣  ╲  ASHENVALE ⌂⌂⌂          ❄ ❄ ❄ ❄ ❄ ❄ ❄ ❄ ❄ ❄  │
 │ ♣♣♣ ⟰ Arbre-Monde ♣  ╲  (ville-hub)  ~~~~ rivière Cendrée ~~~~    │
 │ ♣♣♣♣♣♣♣♣♣♣♣♣♣♣♣♣     VALLÉE D'ASHENVALE      ⛏ PLATEAU DE FER ⛏ │
 │≈≈ falaises ♣♣♣♣    moulins, fermes, ruines    ⛏ Ironhearth ⌂⌂ ⛏  │
 │≈ CÔTE DES  ♣♣   ~~~~~~~~~~~~~~~~~~~~~~~~~     ⛏ Mines de Noirfer ⛏│
 │≈ NAUFRAGES   ~~~~  LAC DU BASSIN ENGLOUTI ~~~   ⚙ BEFFROI ⚙       │
 │≈ phare ⌂ ~~~~~~~~  Cathédrale engloutie ⛪  ~~~  ⚙ D'HORLOGERIE ⚙  │
 │≈≈≈≈≈  ~~~~~~~~~~~ ═══ GRAND VIADUC ═══ ~~~~~~                      │
 │ ░░░░░░░ MARAIS ░░░          ┃                                     │
 │ ░ MIREWATCH ⌂ ░░░░      ╔═══╩═══╗     ✶ L'AIGUILLE DE FER ✶       │
 │ ░░ (pilotis) ░░░░░░     ║AURELIA║        (au centre, sur un        │
 │ ░░░░░░░░░░░░░░░░░░░     ║ cité  ║         piton rocheux)           │
 │ ░░ Barrow des racines   ╚═══════╝                                 │
 │       ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒  │
 │       ▒▒▒▒▒▒▒ TERRES CENDRÉES ▒▒▒▒▒▒▒▒   ▲▲▲ CALDEIRA ▲▲▲  ▒▒▒▒▒  │
 │       ▒▒ forêt calcinée ▒▒ champs d'obsidienne ▲ ♜ FORTERESSE ▲ ▒▒ │
 │       ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒   ▲ D'ASHCROWN  ▲  ▒▒▒  │
 │       ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒   ▲▲▲▲▲▲▲▲▲▲▲▲▲▲      │
 └────────────────────────────────────────────────────────────────┘
        SOUS TOUT LE MONDE : LES TRÉFONDS CENDRÉS (Underdark étoilé)
```

### 1.1 Progression et niveaux recommandés

```
Panthéon (Nv 1) ──► Col des Pèlerins ──► Fort de la Passe (Nv 5-10, 1er château)
                                              │
                          ┌───────────────────┼─────────────────────┐
                          ▼                   ▼                     ▼
               Bois Murmurants (10-20)   Vallée d'Ashenvale    Côte des Naufrages (15-25)
                          │               (hub, 5-15)               │
                          ▼                   │                     │
               Marais Mirewatch (20-35) ◄─────┼──► Plateau de Fer (20-35)
                          │                   │           │
                          └──────► Lac / Cathédrale (30-45)  Beffroi d'Horlogerie (30-45)
                                              │
                         ┌────────────────────┼────────────────────┐
                         ▼                    ▼                    ▼
              Citadelle de Givre (45-60)  Aurelia (50-70)   Forteresse d'Ashcrown (55-75)
                         └────────────────────┼────────────────────┘
                                              ▼
                              Les Tréfonds Cendrés (60-80, optionnel)
                                              ▼
                                 L'Aiguille de Fer (finale, 80+)
```

Comme Elden Ring : les zones « dangereuses » sont **accessibles tôt** (on peut marcher jusqu'à la
toundra au Nv 10 et se faire écraser). Les deux grands remparts (Givre et Ashcrown) sont
**requis** pour ouvrir l'Aiguille (deux Grandes Runes : *Rune de Givre*, *Rune de Braise*).

---

## 2. Technique : comment faire un vrai monde ouvert avec ce moteur

### 2.1 Échelle et streaming

- **Monde 2 048 × 2 048 m**, altitudes de −120 m (Tréfonds) à +260 m (sommet du Panthéon).
- Découpage en **tuiles de 128 m** (16 × 16 = 256 tuiles). Chaque tuile possède :
  - un `TerrainPatch` (cellules de 2 m près du joueur, LOD 4 m / 8 m / 16 m au loin) ;
  - ses `StaticChunk` (props, bâtiments) avec son propre sous-BVH RT ;
  - ses colliders (`WalkTri`, `WallObb`, `WallCylinder`) et sa `CollisionGrid` locale.
- **Rayon de chargement** : props détaillés à 192 m, terrain LOD jusqu'à 1 km, au-delà
  *impostors* : chaînes `build_mountain_ridge`, silhouettes basse résolution des châteaux,
  de l'Aiguille et du volcan **toujours chargées** (≈ 20 k triangles au total).
- Brouillard de distance par région (neige blanche au nord, cendre orange au sud, brume verte
  dans le marais) — cache le pop-in et donne l'ambiance.
- Les dungeons sont des **« cellules intérieures »** : même monde physique (pas d'écran de
  chargement), mais quand le joueur est dedans, on ne charge que la cellule + l'extérieur
  visible par les ouvertures.

> ⚠️ Risque principal : le BVH RT dynamique et le coût par frame. Avant de construire le
> contenu, faire un **prototype de streaming** avec 4 tuiles et mesurer avec
> `tests/perf_probe.rs`.

#### 2.1.1 Moteur de streaming — implémenté (phase A)

| Pièce | Fichier | Rôle |
|---|---|---|
| `Blas` | `src/engine/raytracer.rs` | BVH SAH autonome d'une tuile, construit hors du thread principal |
| Pool statique streamé | `RtScene::new_streaming`, `insert_blas`, `remove_blas` | Les BVH des tuiles sont relogés dans un pool ; un petit arbre de haut niveau (nœuds `[0, top_cap)`) les compose. **Même format de nœuds qu'avant : le shader GPU n'a pas changé.** Allocateur par plages libres, compactage puis doublement si plein. |
| Journal des modifications | `RtScene::static_dirty` | Chaque modification est horodatée ; le GPU ne renvoie que les plages modifiées (`GpuRayTracer::sync_static`), jamais tout le monde. |
| `WorldStreamer` | `src/game/world_stream.rs` | Tuiles de 64 m, **tous les cœurs CPU sauf un** pour construire les tuiles, chargement par ordre de distance, **hystérésis** (charge à R+16 m, décharge à R+48 m), budget de triangles par frame, **cache LRU en RAM = 40 % de la mémoire système**, anneau de 40 m chargé de façon synchrone (aucun trou après une téléportation). |
| Budget GPU | `GpuRayTracer::static_pool_budget`, `src/engine/hw_memory.rs` | VRAM détectée par DXGI ; **70 % de la VRAM** pour la géométrie du monde, limité par la taille max d'un buffer GPU. Quand le budget est plein, les tuiles les plus lointaines sortent pour laisser entrer les plus proches et le brouillard recule pour cacher la coupure. Le pool ne dépasse jamais le plafond. |
| Distance d'affichage | Menu Réglages → *Render Distance* (128 m … 2 km, **Max (GPU)** par défaut = 4 096 m, tout le monde ouvert depuis n'importe quel point, dans la limite du budget GPU), sauvegardée | Coupe les rayons primaires GPU, fond la géométrie dans le brouillard sur les derniers 28 %, limite aussi le rastériseur CPU. |
| `TileSource` + couches | trait, `WorldStreamer::add_layer` | Plusieurs grilles de tuiles cohabitent : l'ancien monde (découpé au démarrage) et le monde ouvert procédural (tuiles générées à la demande par les workers). Chaque source donne une estimation de triangles : le pool GPU est **réservé une seule fois** à la bonne taille au lieu de doubler (et tout renvoyer au GPU) pendant le chargement. |

Mesures (release, RX 6600) : mise à jour du streaming **0,02 ms/frame** en moyenne en traversant
tout le monde à ~60 m/s, pire cas 7,5 ms (téléportation, chargement synchrone) ; rendu GPU
headless ~106 fps en mode hybride.
Commandes : `cargo test --release --test perf_probe -- --ignored --nocapture` et
`cargo run --release -- --bench --gpu --frames 300`.

**Reste à faire** : des imposteurs basse résolution pour l'horizon au-delà de la distance
d'affichage, et mettre en veille l'IA des ennemis hors de portée.

#### 2.1.2 Terrain du monde ouvert — implémenté (phase B)

| Pièce | Fichier | Rôle |
|---|---|---|
| `OpenWorld` | `src/game/open_world.rs` | Monde analytique déterministe de 2 048 × 2 048 m + bande de mer de 768 m à l'ouest, posé à côté de l'ancien monde (origine x = 6 144, z = −1 024). Masques de régions (13 régions), relief (fbm, crêtes, mesas en terrasses, cône et cratère de la caldeira, aiguille de fer, murs de bordure), **plafond en cône autour du Panthéon** (rien ne dépasse le sommet), lac, marais, rivière Cendrée (niveaux toujours descendants), 5 routes nivelées (lacets réguliers du chemin des pèlerins, lacets sur le flanc du volcan), matériaux par pente/altitude/région, scatter déterministe par cellule de 8 m, atmosphère mélangée par position. |
| Tuiles | `src/game/open_world_tiles.rs` | Maillage de 2 m par tuile de 64 m sans couture, eau/lave, 13 gabarits d'arbres/rochers/herbes en cache, Aiguille de fer. **2,9 M triangles pour tout le monde ouvert, 190 ms sur 16 threads** (≈ 2 100 triangles par tuile, 7 000 au maximum en forêt). |
| Physique | `World3D::ow_at` + crochets | Sol (même triangle que le rendu), pentes > 48° bloquantes, collisions des arbres/rochers, eau, lave (85 PV/s), raycast caméra sur le relief, pas de plafond. |
| Atmosphère | `GameState::atmosphere_targets` | Brouillard, ambiance et brouillard de hauteur suivent la région en fondu. |
| Accès | Menu debug (F1) → *OPEN WORLD* (12 lieux), ou `--open-world` (nouvelle partie et bench au sommet du Panthéon) | L'ancien monde reste le départ par défaut tant que les bâtiments ne sont pas faits. |

Mesures (release, RX 6600) : marche Panthéon → bord du cratère **2,9 km à pied** validée par un
test avec la vraie physique du joueur ; streaming le long de la route 0,18 ms/frame en moyenne,
pire cas 4,2 ms ; téléportation 12 ms ; bench GPU au sommet avec tout le monde ouvert chargé
(2,9 M triangles) ≈ 170 fps.

### 2.2 Génération du terrain

Pipeline par tuile, déterministe :

1. **Forme de base** : `fbm2` multi-octaves + **masques de région** (montagne, vallée, plateau,
   caldeira) peints à la main sous forme de petites images de poids ou de fonctions analytiques.
2. **Érosion légère** (thermique, quelques passes) pour casser l'aspect « bruit pur ».
3. **Splines** : routes (`blend_road_spline`), rivières (creusement + `WaterZone` qui suit la
   spline), crêtes de falaises (zones à forte pente → matériau roche + `build_cliff_skirt`).
4. **Aplatissements** : sites de villes, ruines, entrées de dungeons (`flatten_circle`,
   `flatten_rect` avec bordures adoucies).
5. **Trous** : entrées de grottes et puits (`carve_hole_rect`) raccordés à des `build_cavern_tube`.
6. **Peinture** des matériaux par pente/altitude/région : herbe, terre, roche, neige, glace,
   basalte, cendre, boue.
7. **Scatter** (répartition par disque de Poisson, seed par tuile) : arbres, buissons,
   herbes, fleurs, rochers, troncs, champignons, ossements ; densité pilotée par masque.

### 2.3 Nouveaux masques de visibilité

Le masque global u64 est saturé (18 raccourcis, 6 brouillards, 20 murs, 3 chambres). La refonte
en demande des centaines. On passe à un **masque par tuile ou par dungeon** : chaque
`StaticChunk` garde un `u64` **local**, et une table `(tuile, bit) → état global` le relie à la
sauvegarde.

### 2.4 Sauvegarde

`TOMB_COUNT`, `SHORTCUT_COUNT`, `BOSS_COUNT`, `TAVERN_ROOM_COUNT` deviennent des `Vec<bool>` (ou
des tableaux plus grands) avec `#[serde(default)]`, plus une **version de monde** dans la
sauvegarde. Les anciennes sauvegardes sont remises au Panthéon avec leur personnage intact.

### 2.5 Organisation du code

```
src/game/world/
  mod.rs              // World3D, streaming, requêtes physiques (repris de world3d.rs)
  tiles.rs            // découpage, LOD, chargement/déchargement
  terrain_gen.rs      // pipeline §2.2
  biomes.rs           // palettes, scatter, brouillard, lumière par région
  splines.rs          // routes, rivières, crêtes
  kits/               // pièces modulaires (voir §6)
    gothic.rs  rustic.rs  ice.rs  volcanic.rs  cave.rs  clockwork.rs
  settlements/        // ashenvale.rs, mirewatch.rs, ironhearth.rs, hautcol.rs, aurelia_city.rs …
  dungeons/
    layout.rs         // format de données : salles, couloirs, liaisons, pièges, raccourcis
    pantheon.rs  fort_passe.rs  citadelle_givre.rs  ashcrown.rs  beffroi.rs
    cathedrale.rs  aurelia.rs  aiguille.rs  minor/*.rs
```

---

## 3. Les régions du monde ouvert

Pour chaque région : ambiance, terrain, points d'intérêt, ennemis (archétypes existants), tombeaux.

### 3.1 Mont Hiémal — le départ (Nord, altitude 160-260 m)

**Ambiance** : sommet enneigé, vent violent, neige qui tombe en diagonale, ciel bleu-glacé
au-dessus de la mer de nuages. L'Aiguille de Fer se voit au loin dès la sortie du Panthéon.

**Le Panthéon du Miroir** (tutoriel, ~120 × 80 m)
- Grand temple circulaire à coupole effondrée (`build_pantheon_column`, `build_pantheon_dome_rib`,
  `build_dome_roof` à moitié détruit), bassin-miroir central (eau RT existante).
- Le joueur se réveille dans un **sarcophage** au centre du bassin → premier tombeau.
- Ailes latérales : bibliothèque gelée (`build_arcane_bookshelf`, candélabres), salle des
  statues brisées, crypte inférieure.
- Tutoriel intégré : saut au-dessus d'une dalle effondrée, escalade d'une échelle, premier
  piège (dalle à pics), premier ennemi (Hollow Husk), premier coffre.
- **Mini-boss tutoriel** : *Le Gardien du Seuil* sur le parvis enneigé.
- **Le moment « wow »** : on pousse les grandes portes, on sort sur un balcon de pierre :
  vue panoramique sur tout le monde (vallée verte, lac, fumée du volcan, glacier, Aiguille).

**Le Col des Pèlerins** (descente, ~600 m de chemin)
- Sentier en lacets taillé dans la falaise, ponts de corde (`build_suspension_bridge`),
  cairns, statues de pèlerins gelés, grotte de passage chauffée par un feu.
- Raccourci optionnel : **glissade** sur un champ de neige (le `slope_slide_delta` existe déjà).
- **Monastère de Hautcol** : premier village-refuge (6 moines, un forgeron, petit réfectoire
  avec chambre à louer → tombeau, cloche).
- **Fort de la Passe** : premier château (voir §5.1) qui bloque la descente vers la vallée.

**Ennemis** : Frost Revenant, Hollow Husk, Ash Hound (loups blancs), Bone Crossbowman.
**Tombeaux** : Panthéon, Parvis du Panthéon, Grotte du Pèlerin, Monastère de Hautcol.

### 3.2 La Vallée d'Ashenvale — le cœur vert (centre-nord)

**Ambiance** : l'équivalent de Nécrolimbe. Prairies vallonnées, chênes isolés, champs, haies,
murets de pierre, moulins, fermes abandonnées, ruines de tours de guet. Lumière dorée.

**Terrain** : collines douces (amplitude 15-25 m), rivière Cendrée qui serpente vers le lac,
falaises calcaires au bord ouest, petite gorge au sud.

**Points d'intérêt**
- **Ashenvale** (ville-hub, voir §4.1).
- 3 **moulins à vent** (un abrite un sous-sol caché).
- **Ferme Brûlée** : camp de bandits (Blood Flagellants), coffre sur le toit d'une grange.
- **Tour de Guet de Gué-Corbeau** : tour en ruine à escalader par l'extérieur (lierre),
  coffre au sommet + vue.
- **Pont de pierre de la Cendrée** (`build_stone_arch_bridge`) gardé par un chevalier (Black
  Iron Knight) — mini-boss de terrain.
- **Cercle de pierres levées** la nuit (si cycle jour/nuit plus tard) : esprit invoqué.
- **Catacombes du Gué** et **Grotte des Contrebandiers** (dungeons mineurs).
- **Caravane marchande** itinérante qui circule sur la route principale.

**Ennemis** : Hollow Husk (soldats morts), Ash Hound, Bone Crossbowman en patrouille,
Blood Flagellant (bandits).
**Tombeaux** : Carrefour d'Ashenvale, Moulin du Sud, Pont de la Cendrée, Tour de Gué-Corbeau.

### 3.3 Les Bois Murmurants (Ouest)

**Ambiance** : forêt ancienne et dense, troncs immenses, sous-bois sombre, rayons de lumière
volumétrique, lucioles, brume au sol. Sons d'oiseaux et craquements.

**Points d'intérêt**
- **L'Arbre-Monde** : arbre géant (60 m) visible de loin ; on monte à l'intérieur → *Creux de
  la Canopée* (dungeon, §5.8).
- **Hameau des Bûcherons** abandonné (scierie, rondins empilés, cabanes sur pilotis).
- **Clairière des Champignons** (poison, CanopySporeling).
- **Autel de la Sorcière** : PNJ qui vend des sorts.
- Ponts de branches et de lianes entre arbres (parcours facultatif vers un coffre).

**Ennemis** : Rootbound Wraith, Canopy Sporeling, Shadow Stalker.
**Tombeaux** : Lisière Ouest, Hameau des Bûcherons, Racines de l'Arbre-Monde.

### 3.4 La Côte des Naufrages (extrême Ouest)

**Ambiance** : falaises de 60 m qui tombent dans une mer grise, épaves échouées, vent salé,
phare au bout d'une presqu'île.

**Points d'intérêt**
- **Phare de Pierregrise** (dungeon vertical, §5.10).
- **Cimetière des Navires** : épaves explorables (cales, mâts à escalader).
- **Grottes marines** accessibles à marée basse (option : niveau d'eau qui varie).
- Village de pêcheurs en ruine.

**Ennemis** : Hollow Husk noyés, Bone Crossbowman, Plague Acolyte.
**Tombeaux** : Falaise du Guet, Phare.

### 3.5 Le Marais de Mirewatch (Sud-Ouest)

**Ambiance** : eau stagnante (eau RT existante), arbres-saules (`build_weeping_willow_tree`),
roseaux (`build_tall_reeds`), brouillard vert, lanternes sur pilotis.

**Points d'intérêt**
- **Mirewatch** (village sur pilotis, voir §4.2) relié par passerelles.
- **Le Barrow des Racines** (dungeon, §5.9).
- **Tour Engloutie** à moitié dans la boue, à escalader.
- Zones d'**eau empoisonnée** (dégâts sur la durée, comme la lave mais plus faible).

**Ennemis** : Plague Acolyte, Rootbound Wraith, Canopy Sporeling.
**Tombeaux** : Mirewatch, Îlot du Saule, Entrée du Barrow.

### 3.6 Le Lac du Bassin Englouti et le Grand Viaduc (centre)

**Ambiance** : immense lac miroir (réflexions RT), îles boisées, la flèche de la cathédrale
engloutie dépasse de l'eau. Le **Grand Viaduc** (`build_arched_viaduct`, 400 m, 40 m de haut)
traverse le lac du nord au sud jusqu'à Aurelia.

**Points d'intérêt**
- **Cathédrale de Saint-Vael** (legacy dungeon, §5.6) : on y entre par le clocher émergé.
- **Le Grand Viaduc** : route principale vers la capitale, gardée par un **chevalier à
  baliste** (`build_ballista`) ; arches inférieures explorables par des échafaudages.
- **Île de l'Ermite** : PNJ, coffre.
- **Aqueduc Englouti** (dungeon mineur, §5.11) qui relie le lac à Ashenvale.

**Tombeaux** : Rive Nord, Pied du Viaduc, Milieu du Viaduc, Île de l'Ermite.

### 3.7 Le Plateau de Fer (Est)

**Ambiance** : terres rocheuses rouge-ocre, carrières en terrasses, cheminées qui fument,
rails de wagonnets, grues de bois, forges. Ciel gris de fumée.

**Points d'intérêt**
- **Ironhearth** (ville industrielle, voir §4.3).
- **Mines de Noirfer** (gros dungeon, §5.7).
- **Beffroi d'Horlogerie** (legacy dungeon vertical, §5.5) sur une aiguille rocheuse.
- **Carrière Béante** : fosse en terrasses de 80 m, ascenseurs à cage (`build_cage_lift`).
- **Camp de Forgerons** : marchand d'armes lourdes.

**Ennemis** : Forge Golem, Clockwork Sentinel, Black Iron Knight, Blood Flagellant.
**Tombeaux** : Ironhearth, Bord de la Carrière, Fond de la Carrière, Pied du Beffroi.

### 3.8 La Toundra du Croc-de-Givre (Nord-Est)

**Ambiance** : blizzard, glace bleue, aurores boréales, dunes de neige, sapins enneigés
(`build_snow_pine`), lacs gelés, cristaux de glace (`build_ice_crystal_cluster`).
Visibilité réduite par tempête périodique.

**Points d'intérêt**
- **La Citadelle de Givre** (legacy dungeon, §5.2) : château pris dans un glacier.
- **Lac Gelé** : la glace craque si on y court en armure lourde (sol qui s'effondre).
- **Campement des Chasseurs** : refuge, PNJ, chambre dans la cabane principale.
- **Abîme du Croc** (dungeon mineur, crevasse dans le glacier, §5.12).
- Statues de géants gelés à moitié enterrées dans la neige.

**Ennemis** : Frost Revenant, Ash Hound (variante blanche), Abyssal Starborn (la nuit).
**Tombeaux** : Lisière de la Toundra, Campement des Chasseurs, Rive du Lac Gelé, Porte de la Citadelle.

### 3.9 Aurelia, la Cité-Capitale (centre-sud)

Ville fortifiée sur un plateau, murailles de 30 m, toits dorés, dômes. C'est à la fois une
région et un legacy dungeon (§5.4). Le marché intérieur est une zone sûre après le boss.

### 3.10 Les Terres Cendrées et la Caldeira (Sud / Sud-Est)

**Ambiance** : sol noir de cendre, arbres calcinés (`build_charred_ash_tree`), braises qui
volent, rivières de lave, champs d'obsidienne (`build_obsidian_spire`), ciel rouge.

**Points d'intérêt**
- **La Caldeira d'Ashcrown** : volcan de 900 m de diamètre, la **Forteresse d'Ashcrown** est
  construite **au centre**, sur un îlot de basalte au milieu du lac de lave (§5.3).
- **Tranchée des Braises** (dungeon mineur, §5.13).
- **Village des Pèlerins de Cendre** : sanctuaire, PNJ fanatiques.
- **Pont de chaînes** : seule route vers la caldeira, à moitié écroulé.
- Geysers de lave (`build_lava_jet_trap`) et coulées de lave en extérieur.

**Ennemis** : Forge Golem, Ash Hound (enflammés), Blood Flagellant, Black Iron Knight.
**Tombeaux** : Lisière Cendrée, Village des Pèlerins, Lèvre de la Caldeira, Pied de la Forteresse.

### 3.11 Les Tréfonds Cendrés (sous le monde)

Immense caverne (≈ 800 × 600 m, plafond à 80 m) avec un faux ciel étoilé (cristaux
émissifs), rivières souterraines, ruines d'une civilisation antérieure. Accès par les Mines de
Noirfer, un puits dans le Panthéon (tard dans le jeu) et un ascenseur sous Aurelia.
Équivalent des Ruisseaux de Siofra/Nokron. Ennemis : Abyssal Starborn, Shadow Stalker.
Boss : *Le Prince Sans Étoile*.

### 3.12 L'Aiguille de Fer (centre)

Tour de fer colossale (350 m de haut), à moitié fondue, plantée sur un piton au centre du
monde. De la cendre tombe en permanence de son sommet. Fermée par un sceau tant que les
deux Grandes Runes ne sont pas réunies. Donjon final (§5.14).

---

## 4. Villes, tavernes et chambres à louer

### 4.1 Mécanique « louer une chambre »

- Chaque taverne a un **aubergiste** (PNJ). Louer une chambre coûte des âmes/or
  (prix croissant : 300 → 5 000).
- La chambre contient un **lit** + un **cercueil-tombeau** (Iron Spike Tomb) : une fois la
  chambre louée, le tombeau devient un **point de repos et de voyage rapide permanent**.
- La porte de la chambre est verrouillée avant la location (système `MASK_TAVERN_ROOM_BASE`
  existant, à étendre à **10 chambres**).
- Bonus de repos en chambre : buff temporaire « Bien reposé » (+5 % endurance pendant
  10 min) pour donner une raison d'y revenir.

### 4.2 Les établissements

| # | Lieu | Taverne | Particularité |
|---|---|---|---|
| 1 | Monastère de Hautcol | *Le Réfectoire du Pèlerin* | Première chambre, pas chère. Cheminée, longues tables de moines. |
| 2 | Ashenvale | *Le Corbeau Ivre* | Grande taverne à 2 étages, balcon intérieur, barde, tableau d'avis de quêtes. |
| 3 | Ashenvale | *La Lanterne Rouge* (bas quartier) | Petite auberge louche, chambre avec trappe secrète vers l'aqueduc. |
| 4 | Mirewatch | *Le Héron Noyé* | Sur pilotis, plancher qui grince, vue sur le marais. |
| 5 | Ironhearth | *L'Enclume Froide* | Bar de mineurs, comptoir en fer, chopes, bagarre scriptée. |
| 6 | Côte des Naufrages | *La Coque Retournée* | Taverne faite dans une épave renversée. |
| 7 | Campement des Chasseurs | *La Peau d'Ours* | Cabane en rondins, peaux de bêtes, feu central. |
| 8 | Aurelia | *Les Trois Couronnes* | Auberge noble, lustres, chambre la plus chère et la plus luxueuse. |
| 9 | Village des Pèlerins de Cendre | *Le Dernier Repos* | Taverne de pèlerins à moitié en ruines. |
| 10 | Caravane | *La Roulotte* | Chambre mobile : le tombeau suit la caravane (bonus fun). |

### 4.3 Habillage intérieur (obligatoire pour chaque taverne)

Comptoir (`build_tavern_bar_counter`), étagère à bouteilles (`build_backbar_bottle_shelf`),
tables, chaises, tabourets, bancs, tonneaux, cheminée (`build_tavern_hearth_fireplace`),
**lustres à bougies** (`build_chandelier`), **torches murales** (`build_wall_torch_sconce`),
bougies sur les tables (`build_candle_cluster`), **tableaux encadrés** (nouveau mesh), trophées
de chasse (nouveau), tapis (nouveau), escalier vers l'étage, chambres avec lit
(`build_inn_bed`), commode, cercueil. Lumière chaude dominante + éclairage RT des flammes.

### 4.4 Les villes

**Ashenvale** (hub, ≈ 250 × 200 m)
- Muraille basse en pierre, deux portes, place du marché avec fontaine-puits, église,
  forge (`build_blacksmith_smithy`), étals (`build_market_stall`), maisons à colombages à
  toits pentus (`build_pitched_roof_and_details`), ruelles tortueuses **non alignées sur la
  grille**, lampadaires (`build_street_lantern_post`), charrettes, chats.
- Quartier bas au bord de la rivière avec moulin à eau, quais, bateaux.
- PNJ : forgeron, marchand, sorcière, prêtre, maître des quêtes, aubergistes.
- Sous la ville : puits → Aqueduc Englouti.

**Mirewatch** : maisons de bois sur pilotis, passerelles, barques, lanternes vertes.

**Ironhearth** : ville de pierre sombre et de fer, cheminées, rails, monte-charges, grande forge
communale où le forgeron améliore jusqu'à +10.

**Aurelia** : voir §5.4.

---

## 5. Les dungeons

### Légende des mécaniques

| Symbole | Mécanique | État dans le moteur |
|---|---|---|
| ⤴ | Saut de précision | Existe (`try_start_jump`) |
| ✋ | Accrochage de rebord / escalade | Existe (`find_grabbable_ledge`, `ClimbSurface`, `ClimbPole`) |
| ⇄ | Plateformes mobiles | Existe (`MovingPlatform::pos_at`) |
| ▦ | Sol qui s'effondre | Existe (`CrumblingFloor`) |
| ═ | Poutres d'équilibre | Existe (`build_balance_beam`) |
| ⚠ | Pièges (12 types) | Existe (`TrapKind`) |
| ↻ | **Plateforme rotative / engrenage** | **Nouveau** |
| ≋ | **Niveau d'eau/lave variable** | **Nouveau** (déplacer `WaterZone`/`LavaZone` dans le temps) |
| ⇶ | **Rafales de vent** qui poussent le joueur | **Nouveau** |
| ⛓ | **Chaînes/cordes de descente rapide** | Nouveau (variante de `ClimbPole` inclinée) |
| ◫ | **Pont-levis / passerelle rétractable à levier** | Partiel (`TrapLever`, drawbridge) |
| ❄ | **Glace glissante** (friction réduite) | **Nouveau** (`sample_surface_kind` → friction) |
| 🛗 | Ascenseurs à cage | Existe (`build_cage_lift`) |
| 👁 | Murs illusoires / murs destructibles | Existe |

Chaque dungeon majeur : 1-3 mini-boss, 1 boss, 15-40 coffres, au moins **une séquence de
parcours pure** (sans ennemis) et **une salle-piège mémorable**.

### 5.0 Philosophie : des raccourcis, pas des tombeaux (Dark Souls 1 / Elden Ring)

Les tombeaux sont **rares** dans les dungeons. Ce qui rend la progression supportable, ce sont
les **raccourcis** qu'on débloque en avançant et qui **ramènent au dernier tombeau** ou
**ouvrent un autre endroit du château**. Ouvrir une porte et reconnaître la cour du début
doit être un moment de soulagement.

**Règles de densité**

| Type | Tombeaux | Raccourcis |
|---|---|---|
| Legacy dungeon (château) | 2 max à l'intérieur : 1 à l'entrée, 1 à mi-parcours (souvent caché). **Aucun devant le boss** : c'est un raccourci qui y ramène. | 5-8, dont au moins 2 qui **relient deux ailes** du château entre elles |
| Gros dungeon (mines, cathédrale, phare…) | 1 à l'entrée, parfois 1 caché | 3-5 |
| Dungeon mineur | 1 à l'entrée | 1-2 (le dernier ramène toujours à l'entrée après le boss) |

**Types de raccourcis (mécanique commune `Shortcut`)**

| Type | Comportement | Exemple |
|---|---|---|
| **Porte à sens unique** | Verrouillée « de l'autre côté » : s'ouvre seulement depuis l'intérieur | Porte des cachots qui donne sur la cour |
| **Échelle à faire tomber** | Échelle relevée qu'on pousse depuis le haut | Puits de la tour de garde |
| **Ascenseur** | Plateforme ou cage qu'on appelle d'un levier, qui reste à l'étage où on l'a laissée | Monte-charge de la Fonderie |
| **Pont-levis / passerelle** | Abaissé par un levier ou un treuil | Pont-levis de la Bibliothèque |
| **Herse / grille** | Levée par une manivelle d'un seul côté | Grille de l'égout |
| **Clé** | Ouvre une porte précise ; la clé est trouvée ailleurs dans le château | Clé de l'Armurerie |
| **Mur à casser / mur illusoire** | Révèle un passage | Mur fissuré vers la crypte |
| **Planche / poutre à pousser** | Fait un pont au-dessus d'un vide | Cascades gelées |
| **Chaîne / corde** | Descente rapide à sens unique | Tour de la Reine → Banquet |
| **Vanne** | Change un niveau d'eau, ouvre un passage | Réseau d'aqueducs |

**Règle de conception** : chaque section de château se termine par un raccourci vers une
section précédente avant de proposer un nouveau tombeau. Un joueur qui ouvre tous les
raccourcis doit pouvoir aller **du tombeau d'entrée au boss en moins de 90 secondes**.

**Le monde lui-même est interconnecté** (style Lordran) : les dungeons se raccordent entre
eux par des passages secrets, des ascenseurs et surtout le **Réseau des Aqueducs** (§5.16).
Exemples : les Mines de Noirfer débouchent dans les Tréfonds ; un ascenseur des Tréfonds
remonte au Panthéon ; les égouts d'Aurelia rejoignent la Cathédrale Engloutie ; l'Abîme du
Croc ouvre une porte arrière de la Citadelle de Givre.

**Sauvegarde** : chaque raccourci est un drapeau persistant ; ouvert une fois, il reste ouvert
dans tous les cas (mort, voyage rapide, rechargement).

---

### 5.1 Fort de la Passe — *premier château* (Mont Hiémal, Nv 5-10)

**Taille** : ≈ 180 × 140 m, 5 niveaux verticaux. Rôle : le « Château de Voilorage » du jeu,
plus petit. Bloque le col entre la montagne et la vallée.

**Approches** (comme Voilorage, trois routes) :
1. **Porte principale** : barbacane, balistes sur les remparts, herse. Suicidaire.
2. **Le flanc ouest** : escalader une paroi rocheuse (✋) puis entrer par une latrine.
3. **Les écuries** : traverser la cour basse par les toits (⤴).

**Sections**
1. *Cour de la Barbacane* — archers, chiens, chaudrons.
2. *Les Remparts* — chemin de ronde étroit, balistes (pièges à carreaux), vent latéral (⇶).
3. *La Grande Salle* — tables de banquet renversées, **lustres** qu'on peut faire tomber en
   frappant la corde (dégâts sur les ennemis dessous), tapisseries, **tableaux**.
4. *La Tour de Garde* — escalier en colimaçon (`build_spiral_staircase`), sols effondrés (▦),
   on remonte par une échelle cachée.
5. *Les Cachots* — cellules (`build_prison_bars`), un PNJ prisonnier à libérer, piège à cage
   (DropCageTrap).
6. *Le Donjon* — boss.

**Tombeaux** : 1 seul à l'intérieur, dans la Grande Salle (plus celui du Monastère dehors).
**Raccourcis** (5)
1. Porte latérale de la Barbacane, ouverte depuis la cour → ramène au Monastère.
2. Échelle à faire tomber de la Tour de Garde → cour basse.
3. Porte des cachots (sens unique) → cour de la Barbacane.
4. Pont-levis des Remparts → relie l'aile ouest (latrines) à l'aile est (écuries).
5. Ascenseur de la cour vers le donjon → le boss est à 40 s de la Grande Salle.
**Mini-boss** : *Capitaine de la Herse* (Black Iron Knight renforcé).
**Boss** : **Syrith, la Lame du Col** (existant) dans la salle du trône à ciel ouvert, neige qui tombe.
**Récompense** : clé du Col (ouvre la descente vers la vallée), arme de Syrith.

---

### 5.2 La Citadelle de Givre — *château dans la glace* (Toundra, Nv 45-60)

**Concept** : un château royal englouti par un glacier vivant il y a mille ans. La moitié
de l'architecture est **prisonnière de la glace** : on voit les salles à travers des murs de
glace translucide (matériau `MAT_ICE` + réfraction RT), certaines pièces sont figées en plein
banquet.

**Taille** : ≈ 300 × 260 m, 120 m de dénivelé (du sommet du glacier au lac sous-glaciaire).

**Approche** : traverser le Lac Gelé (sol qui craque) → la **Porte de Glace** (immense herse
gelée qu'on brise en activant 3 braseros autour).

**Sections**
1. **Le Glacis** — esplanade balayée par le blizzard (⇶ rafales périodiques qui poussent vers
   le vide), statues de chevaliers gelés qui **s'animent** (Frost Revenant).
2. **La Cour Pétrifiée** — cour du château à moitié sous la glace. Les toits des maisons
   sont le seul chemin (⤴). Stalactites qui tombent quand on passe dessous (nouveau piège :
   *Icicle Drop*, variante de CrushingBlock).
3. **La Salle du Banquet Figé** — banquet complet piégé dans la glace : convives, lustres
   gelés, plats. On traverse **sur la table** et les lustres suspendus (⤴ ✋). Les murs de glace
   laissent voir les salles adjacentes inaccessibles pour l'instant (teasing).
4. **Les Cascades Gelées** — immense puits vertical de 60 m où une cascade a gelé :
   - descente en escaladant la cascade (✋ `MossyRockWall` → nouvelle variante *Ice Wall*),
   - plateformes de glace qui **dérivent** sur un courant d'eau sous-glaciaire (⇄),
   - **geysers de givre** (`FrostGeyser`) qui projettent vers le haut (utilisés comme tremplins ?).
5. **La Bibliothèque Cristalline** — bibliothèque sur 4 étages autour d'un cristal central,
   passerelles de glace (❄ glissantes), murs illusoires, PNJ sorcier gelé à libérer.
6. **Les Galeries du Glacier** — tunnels naturels dans la glace bleue (`build_cavern_tube`
   avec matériau glace), crevasses à sauter, sol de glace qui casse (▦).
7. **Le Lac Sous-Glaciaire** — grotte gigantesque, lac sombre, plateformes de glace flottantes
   qui coulent si on reste dessus plus de 3 s (▦ + ⇄).
8. **La Tour de la Reine** — tour en colimaçon extérieure, le blizzard s'intensifie à chaque
   étage, rampes de glace glissantes (❄) qui font redescendre si on ne court pas.
9. **Le Trône de Givre** — boss.

**Pièges signature** : rafales de vent, stalactites, glace glissante, plateformes qui coulent,
geysers de givre, statues qui s'animent.

**Tombeaux** : 2 seulement — Porte de Glace (dehors) et un tombeau **caché derrière un mur
illusoire** de la Bibliothèque Cristalline.

**Raccourcis** (7)
1. Herse de la Cour Pétrifiée levée depuis l'intérieur → Porte de Glace.
2. Planche de glace à pousser au-dessus de la Salle du Banquet → relie le banquet à la cour.
3. Pont-levis de la Bibliothèque (◫) → Cour Pétrifiée (relie l'aile du savoir à l'aile civile).
4. Ascenseur de glace du Lac Sous-Glaciaire → Glacis.
5. Porte à sens unique des Galeries → pied des Cascades Gelées.
6. Chaîne de descente rapide (⛓) de la Tour de la Reine → Salle du Banquet.
7. Porte arrière des cuisines → Abîme du Croc (lien avec un autre dungeon).
**Mini-boss** : *Le Sénéchal Figé* (banquet), *Le Gardien du Lac* (créature sous la glace qui
attaque quand on traverse).
**Boss** : **Hivernelle, la Reine Prise dans le Givre** — combat en 2 phases ; en phase 2 elle
gèle le sol de l'arène (glissant) et fait tomber le plafond de glace.
**Récompense** : **Grande Rune de Givre**, armure royale gelée, sort de glace.

---

### 5.3 La Forteresse d'Ashcrown — *château au milieu du volcan* (Caldeira, Nv 55-75)

**Concept** : une forteresse-forge construite **dans le cratère**, sur un piton de basalte au
milieu d'un lac de lave. Ses fondations sont des forges qui puisent la chaleur du magma. Le
niveau de lave **monte et descend** au rythme du « cœur » du volcan.

**Taille** : ≈ 320 × 320 m, 140 m de dénivelé (de la lèvre du cratère au cœur magmatique).

**Approche**
1. Monter sur la lèvre du volcan (sentier, coulées de lave, Ash Hounds enflammés).
2. **Le Pont de Chaînes** : pont suspendu de 200 m au-dessus du lac de lave, à moitié détruit.
   Il faut passer par des **nacelles de fer** suspendues aux chaînes (⇄) et des segments qui
   s'effondrent (▦). Des Forge Golems lancent des boulets depuis la forteresse.
3. Alternative cachée : grottes de la paroi du cratère → entrée par les fonderies.

**Sections**
1. **La Porte d'Obsidienne** — portes de 20 m, statues de forgerons géants.
2. **Les Remparts Ardents** — chemin de ronde avec **balayeurs de flammes** (`FlameSweeper`)
   et jets de lave (`LavaJet`) cadencés. Vue vertigineuse sur le lac de lave.
3. **La Grande Fonderie** — salle immense (80 m de haut) : creusets géants sur rails qui
   traversent la salle (⇄, on saute dessus), coulées de métal en fusion, chaînes de grues,
   bras mécaniques qui écrasent (CrushingBlock). **Séquence de parcours principale.**
4. **Les Soufflets** — salle avec d'énormes soufflets : quand ils soufflent, rafales de
   chaleur (⇶) qui repoussent ; on s'abrite derrière des piliers.
5. **Le Puits de Magma** — descente dans le piton : la lave **monte** (≋) — on doit grimper
   (échelles, chaînes, plateformes) plus vite qu'elle. Séquence chronométrée mémorable.
   Un levier en bas inverse le cycle → la lave redescend et révèle des passages cachés.
6. **L'Armurerie Royale** — halles de chevaliers, râteliers (`build_weapon_rack`), armures
   exposées, tableaux de rois forgerons, lustres de fer.
7. **Le Cœur du Volcan** — grotte de magma sous la forteresse : îlots de basalte qui
   **coulent et remontent** (⇄ ≋), colonnes d'obsidienne, pluie de braises.
8. **La Salle du Trône d'Enclume** — boss.

**Pièges signature** : lave montante, balayeurs de flammes, creusets mobiles, presses,
jets de lave, sols de magma qui craquent, boulets.

**Tombeaux** : 2 à l'intérieur — Fin du Pont de Chaînes et Armurerie (Lèvre de la Caldeira
reste dehors).

**Raccourcis** (8)
1. Pont-levis des Remparts (◫) → Pont de Chaînes (plus besoin de refaire la traversée).
2. Monte-charge de la Fonderie → Porte d'Obsidienne.
3. Porte à sens unique des Soufflets → Remparts Ardents.
4. Toboggan de scories (glissade) de l'Armurerie → Puits de Magma.
5. Levier du Puits de Magma : fait descendre la lave et ouvre une galerie vers la Fonderie.
6. Pont roulant (grue) de la Fonderie → relie l'aile ouest (forges) à l'aile est (armurerie).
7. Clé de l'Armurerie → porte du Cœur du Volcan.
8. Ascenseur de basalte du Cœur → antichambre du trône (aucun tombeau devant le boss).
**Mini-boss** : *Le Maître de Forge* (Forge Golem géant dans la Fonderie), *Le Ver de Magma*
(surgit de la lave dans le Cœur).
**Boss** : **Ignis, Souverain de la Caldeira** (existant) — l'arène est une plateforme sur le
lac de lave ; à 50 % de vie, la lave monte et réduit l'arène.
**Récompense** : **Grande Rune de Braise**, marteau d'Ignis, armure de forge.

---

### 5.4 Aurelia, la Cité-Capitale (centre-sud, Nv 50-70)

**Concept** : l'équivalent de Leyndell. Capitale dorée, intacte en apparence mais tenue par un
ordre de chanteurs fanatiques (Cathedral Cantor). Énorme legacy dungeon *ouvert* : plusieurs
chemins, toits, égouts.

**Taille** : ≈ 400 × 350 m.

**Sections**
1. **La Porte du Viaduc** — on arrive par le Grand Viaduc, gros portail gardé.
2. **Le Quartier des Remparts** — murailles à escalader, tours.
3. **Les Toits Dorés** — réseau de toits, gouttières, poutres (═), dômes glissants. Chemin
   alternatif vers le centre.
4. **Le Grand Marché** — place immense, fontaines, statues, étals. Zone de combat ouverte.
5. **Les Égouts Royaux** — sous la ville, eau qui monte (≋), rats, prisonniers. Mène aux
   Tréfonds Cendrés par un ascenseur.
6. **La Grande Bibliothèque** — rayonnages sur 6 étages, échelles roulantes (⇄ horizontaux),
   balcons, escaliers en colimaçon.
7. **Le Palais d'Or** — galeries de tableaux, salles de bal à **lustres de cristal**, jardin
   suspendu.
8. **La Salle du Chœur** — boss.

**Boss** : **Aurelia, Matriarche du Chœur** (existant, déplacée de la cathédrale ici) ;
**Mini-boss** : *Les Jumeaux Héraults*, *Le Juge Doré*.
**Après le boss** : la ville devient une zone sûre avec marchands et la taverne *Les Trois Couronnes*.

---

### 5.5 Le Beffroi d'Horlogerie (Plateau de Fer, Nv 30-45)

**Concept** : tour d'horloge de 150 m sur une aiguille rocheuse. Dungeon **vertical** : on
monte à l'intérieur d'un mécanisme géant.

**Sections** (de bas en haut)
1. *Les Fondations* — salles des contrepoids, pendules (`PendulumBlade`) géants.
2. *La Salle des Engrenages* — **engrenages géants qui tournent** (↻), on saute de dent en dent.
3. *La Cage d'Escalier Brisée* — escalier en colimaçon effondré, on monte par les **chaînes
   des contrepoids** qui montent et descendent (⇄ verticales).
4. *L'Atelier de l'Horloger* — automates (Clockwork Sentinel), établis, tableaux techniques.
5. *Le Cadran* — on passe **à l'extérieur**, sur les aiguilles de l'horloge qui bougent (↻)
   au-dessus du vide, avec le vent (⇶).
6. *Le Clocher* — boss sous les cloches ; chaque coup de cloche étourdit.

**Boss** : **Ferrum, l'Arch-Automate** (existant).
**Tombeaux** : 1 au pied. **Raccourcis** (4) : contrepoids qu'on décroche pour faire un
ascenseur entre Fondations et Atelier, porte de l'Atelier vers l'extérieur du cadran,
chaîne de descente du Clocher, ascenseur-cage du sommet au pied (`build_cage_lift`).

---

### 5.6 La Cathédrale Engloutie de Saint-Vael (Lac, Nv 30-45)

**Concept** : cathédrale gothique sous le lac. On y entre par la flèche qui dépasse de l'eau
et on **descend**. Mécanique centrale : **3 vannes** qui vident l'eau étage par étage (≋),
ouvrant de nouvelles zones.

**Sections**
1. *La Flèche* — descente à l'intérieur de la flèche (échelles, poutres).
2. *Les Tribunes* — balcons hauts de la nef, **vitraux** (`MAT_GLASS`, lumière colorée RT),
   poutres d'équilibre au-dessus de la nef inondée (═).
3. *La Nef* (après 1ʳᵉ vanne) — bancs renversés, algues, lustres tombés.
4. *Le Cloître Noyé* — jardins sous l'eau, plateformes flottantes.
5. *La Crypte* (après 3ᵉ vanne) — sarcophages, ossuaire, murs illusoires.
6. *Le Chœur Englouti* — boss.

**Boss** : **Vaelor, le Saint Noyé** (existant). **Mini-boss** : *La Chantre Noyée*.

---

### 5.7 Les Mines de Noirfer (Plateau de Fer, Nv 25-40)

Réseau de puits verticaux (100 m), wagonnets sur rails (**nouveau : wagonnet qu'on chevauche**
= plateforme mobile sur spline), ascenseurs à cage, galeries étayées en bois, poches de gaz
(`PoisonVent`), sols de planches qui cèdent (▦), smelters, rivière souterraine. Le fond
débouche sur les **Tréfonds Cendrés**.
**Boss** : **Malakor, le Contremaître de Fer** (existant). **Mini-boss** : *Golem des Galeries*.

### 5.8 Le Creux de la Canopée (Bois Murmurants, Nv 15-25)

Dungeon **à l'intérieur de l'Arbre-Monde** : on monte par le tronc creux. Racines-escaliers,
lianes à escalader (✋), plateformes de champignons qui rebondissent (**nouveau : tremplin**),
ponts de branches au sommet, nids géants. Sortie par la cime : vue sur toute la forêt.
**Boss** : *La Mère des Spores*.

### 5.9 Le Barrow des Racines (Marais, Nv 20-30)

Tumulus funéraire envahi par des racines. Couloirs étroits, eau empoisonnée, racines qui
bougent (murs qui s'ouvrent/se ferment cycliquement), crypte à piliers.
**Boss** : *Le Roi-Racine*.

### 5.10 Le Phare de Pierregrise (Côte, Nv 15-25)

Tour de 70 m sur une falaise. Montée par l'intérieur (escalier effondré → échelles et
corniches extérieures avec rafales marines ⇶). La lumière du phare au sommet est une lentille
géante tournante (↻) qui **aveugle**. Grottes marines au pied.
**Boss** : *Le Gardien de la Lanterne*.

### 5.11 Les Citernes d'Ashenvale (sous Ashenvale, Nv 10-20)

Première porte du **Réseau des Aqueducs** (§5.16). Citernes à colonnes, vannes, grilles.
**Boss** : *La Bête des Citernes*. Après le boss, la grande vanne ouvre la branche Nord du réseau.

### 5.12 L'Abîme du Croc (Toundra, Nv 40-50)

Crevasse de 90 m de profondeur dans le glacier : descente par parois de glace, ponts de
glace qui cèdent, grottes de cristal. Raccourci secret vers la Citadelle de Givre.

### 5.13 La Tranchée des Braises (Terres Cendrées, Nv 45-55)

Faille volcanique : coulée de lave au fond, passerelles de fer, jets de lave, geysers.
Mini-boss : *Le Salamandrin*.

### 5.14 L'Aiguille de Fer — donjon final (Nv 80+)

1. *Le Parvis Scellé* — le sceau se brise avec les deux Grandes Runes.
2. *La Spirale Extérieure* — rampe qui s'enroule autour de la tour sur 200 m, vent, cendre,
   plateformes arrachées.
3. *Les Salles Fondues* — intérieur où le métal a coulé : sols en pente, coulées figées.
4. *Le Mécanisme Central* — engrenages colossaux (↻) et pistons.
5. *Le Sommet* — arène à ciel ouvert au-dessus des nuages, vue sur tout le monde parcouru.
**Boss final** : **Le Forgeur Premier** (2 phases, transition = la tour s'effondre partiellement).

### 5.15 Dungeons mineurs (catacombes, grottes, tours)

24 petits dungeons (5-15 min chacun), répartis dans le monde, chacun avec un tombeau à
l'entrée, une mécanique et un mini-boss :

| # | Nom | Région | Type | Mécanique principale |
|---|---|---|---|---|
| 1 | Crypte du Panthéon | Mont Hiémal | Crypte | Tutoriel des pièges |
| 2 | Grotte du Pèlerin | Mont Hiémal | Grotte | Escalade de glace |
| 3 | Catacombes du Gué | Vallée | Catacombes | Lames pendulaires, levier |
| 4 | Grotte des Contrebandiers | Vallée | Grotte | Bandits, tonneaux explosifs |
| 5 | Sous-sol du Moulin | Vallée | Cave | Mur illusoire, chambre secrète |
| 6 | Tour de Gué-Corbeau | Vallée | Tour | Escalade extérieure |
| 7 | Scierie Hantée | Bois | Ruine | Scies circulaires (`SawbladeTrack`) |
| 8 | Grottes Marines | Côte | Grotte | Marée (≋) |
| 9 | Tour Engloutie | Marais | Tour | Sols effondrés, poison |
| 10 | Catacombes des Saules | Marais | Catacombes | Rochers roulants |
| 11 | Carrière Béante | Plateau | Fosse ouverte | Ascenseurs, ponts de planches |
| 12 | Forge Abandonnée | Plateau | Ruine | Presses, flammes |
| 13 | Grotte de Cristal | Toundra | Grotte | Plateformes qui coulent |
| 14 | Crypte des Géants | Toundra | Crypte | Statues animées |
| 15 | Ossuaire Cendré | Terres Cendrées | Catacombes | Pièges à fléchettes + plaques |
| 16 | Égout d'Aurelia | Aurelia | Égout | Niveau d'eau, rats |
| 17 | Puits du Monastère | Mont Hiémal | Puits | Descente en rappel, échelles à faire tomber |
| 18 | Crypte des Moines | Mont Hiémal | Crypte | Cloches qui réveillent les morts |
| 19 | Glacière Royale | Toundra | Cave | Sol glissant, chariots de glace |
| 20 | Grotte aux Lucioles | Bois | Grotte | Obscurité totale, lumière portée |
| 21 | Tunnel des Contrebandiers | Côte | Tunnel | Marée, porte à sens unique vers le Phare |
| 22 | Puits de Scories | Terres Cendrées | Mine | Wagonnets, gaz inflammable |
| 23 | Catacombes Dorées | Aurelia | Catacombes | Sarcophages piégés, murs illusoires |
| 24 | Laboratoire du Plateau | Plateau | Ruine | Automates en sommeil, vapeur |

### 5.16 Le Réseau des Aqueducs Souterrains (sous tout le monde, Nv 10-60)

**Concept** : avant l'Aiguille, un empire bâtisseur a creusé un réseau d'aqueducs qui
amenait l'eau de fonte du Mont Hiémal à toutes les villes. C'est un **méga-dungeon en
étoile**, ouvert progressivement, qui sert aussi de **réseau de raccourcis souterrain**
entre les régions. On n'y entre jamais par le haut sans l'avoir ouvert par le bas.

**Carte schématique**

```
                 [Réservoir du Glacier]  (sous le Mont Hiémal)
                          │  conduite forcée (chute d'eau 60 m)
                          ▼
  [Puits du Monastère]──►[GRAND COLLECTEUR]◄──[Citernes d'Ashenvale]
                          │  (salle hub 120 m,   │
                          │   colonnes, 4 vannes)│
       ┌──────────────────┼──────────────────────┼─────────────────┐
       ▼                  ▼                      ▼                 ▼
 BRANCHE OUEST      BRANCHE SUD            BRANCHE EST       BRANCHE PROFONDE
 Canal des Saules   Pont-Aqueduc           Conduite de Fer   Déversoir Noir
 → Mirewatch        Souterrain (canyon     → Ironhearth,     → Tréfonds Cendrés
 → Barrow des       sous le lac)           Mines de Noirfer  (cascade de 80 m)
   Racines          → Cathédrale Engloutie
                    → Égouts d'Aurelia
```

**Sections**
1. **Les Citernes d'Ashenvale** (entrée, §5.11) — forêt de colonnes dans l'eau, barques.
2. **Le Grand Collecteur** — hub circulaire de 120 m de diamètre sous la vallée. 4 vannes
   géantes ; chaque vanne fermée ouvre une branche en vidant son canal (≋). Une seule
   tombe du réseau ici : tout le reste se fait par raccourcis.
3. **Le Réservoir du Glacier** — immense lac souterrain sous la montagne, glace au plafond,
   conduite forcée qu'on descend en glissant (glissade sur rampe mouillée).
4. **Branche Ouest — Canal des Saules** — tunnels envahis par les racines du marais, eau
   empoisonnée, rats géants, pont de racines. Sort par un puits au centre de Mirewatch.
5. **Branche Sud — Le Pont-Aqueduc Souterrain** — moment-signature : un aqueduc de 300 m
   sur arches de 50 m de haut, **dans un canyon souterrain** sous le lac. Des cascades
   tombent du plafond (le fond du lac qui fuit). Vent, éboulements, arches effondrées à
   franchir en sautant. Mène à la crypte de la Cathédrale Engloutie et aux égouts d'Aurelia.
6. **Branche Est — La Conduite de Fer** — canalisations de fer, pompes à vapeur,
   roues à aubes géantes qui tournent (↻, on marche sur les pales), pistons. Sort dans les
   Mines de Noirfer et sous la grande forge d'Ironhearth.
7. **Branche Profonde — Le Déversoir Noir** — l'eau tombe dans le noir. Descente le long de
   la cascade par des échafaudages pourris (▦), chaînes (⛓) et corniches (✋), jusqu'aux
   Tréfonds Cendrés.
8. **Le Bassin des Écluses** — salle d'écluses sur 3 niveaux : on monte de niveau en faisant
   monter l'eau sous des radeaux (≋ + ⇄). Énigme de vannes.

**Ennemis** : Hollow Husk noyés, Plague Acolyte, Shadow Stalker, rats (nouveau, petit
archétype rapide), Clockwork Sentinel dans la branche Est.

**Raccourcis du réseau** (12) — c'est la grande toile de Lordran du jeu :

| # | Raccourci | Relie |
|---|---|---|
| R1 | Grille du puits d'Ashenvale (manivelle depuis le bas) | Citernes ↔ place du marché |
| R2 | Vanne Nord | Grand Collecteur ↔ Réservoir du Glacier |
| R3 | Échelle du Puits du Monastère | Réservoir ↔ Monastère de Hautcol |
| R4 | Vanne Ouest + puits de Mirewatch | Collecteur ↔ Mirewatch |
| R5 | Porte de racines (à brûler) | Canal des Saules ↔ Barrow des Racines |
| R6 | Vanne Sud + ascenseur du Pont-Aqueduc | Collecteur ↔ Cathédrale Engloutie (crypte) |
| R7 | Grille des égouts royaux | Pont-Aqueduc ↔ Égouts d'Aurelia (évite les remparts) |
| R8 | Vanne Est | Collecteur ↔ Conduite de Fer |
| R9 | Monte-charge à vapeur | Conduite de Fer ↔ forge d'Ironhearth |
| R10 | Porte de la galerie 4 | Conduite de Fer ↔ Mines de Noirfer (niveau 3) |
| R11 | Chaîne du Déversoir | Collecteur → Tréfonds Cendrés (sens unique) |
| R12 | Ascenseur des Tréfonds | Tréfonds ↔ crypte du Panthéon (retour au départ) |

**Boss** : *La Bête des Citernes* (entrée), *L'Hydre des Écluses* (Bassin des Écluses),
*Le Fontainier*, ingénieur mort-vivant dans la Conduite de Fer.

### 5.17 La Prison de l'Oubli (falaise de la Côte, Nv 30-45)

Prison creusée dans une falaise de 120 m au-dessus de la mer. **Dungeon vertical** : on
entre par le **bas** (grotte marine) et on remonte de cellule en cellule.
- Cellules suspendues dans le vide (`build_hanging_cage`) qu'on traverse en sautant de cage en cage.
- Tour de garde centrale avec escalier en colimaçon effondré, passerelles de bois (═ ▦).
- Salle des tortures : lames pendulaires, scies, roue.
- Promenade des gardes à l'**extérieur** de la falaise : corniches, vent marin (⇶).
- Clés de cellules qui libèrent des PNJ (marchands, alliés invocables).
**Tombeau** : 1 (grotte d'entrée). **Raccourcis** (5) dont une cage-ascenseur sur la face de
la falaise et une porte vers le Tunnel des Contrebandiers.
**Boss** : *Le Geôlier aux Mille Clés*.

### 5.18 La Nécropole des Rois (sous Aurelia, Nv 55-70)

Catacombes royales immenses sous la capitale : 4 niveaux de galeries, chacune pour une
dynastie. Ossuaires, rivières de cendres, sarcophages géants, statues de rois qui tiennent
des épées (qui tombent : piège). Un niveau entier est un **labyrinthe de murs mobiles** qui
pivotent quand on actionne des leviers (↻). Lien direct vers la Branche Sud de l'aqueduc.
**Tombeau** : 1. **Raccourcis** (6). **Boss** : *Le Roi Sans Couronne*.

### 5.19 L'Observatoire de Haute-Étoile (crête du Mont Hiémal, Nv 35-50)

Académie de mages perchée sur une crête au-dessus du vide, reliée à la montagne par des
ponts suspendus. Bibliothèques circulaires, **planétaire géant** (anneaux qui tournent ↻ sur
lesquels on marche), télescope à escalader, salles d'expériences ratées (sols de cristal qui
explosent). Sorts de magie astrale en récompense.
**Tombeau** : 1. **Raccourcis** (5) dont un pont-levis vers le Monastère.
**Boss** : *L'Astronome Rêveur*.

### 5.20 Le Manoir Vesper (lisière des Terres Cendrées, Nv 40-55)

Manoir aristocratique décadent (équivalent du Manoir du Volcan). Salons à **tableaux**,
lustres, tapis, grand escalier, salle de bal. Les tableaux sont des portails : interagir avec
un tableau téléporte vers le lieu peint (énigmes de tableaux, nouveau). Passages secrets
derrière les bibliothèques, caves à vin, serre en ruine. Une aile brûle encore.
**Tombeau** : 1 dans la chambre louée du manoir (le Manoir fait aussi taverne pour les
invités). **Raccourcis** (5). **Boss** : *Dame Vesper et son Mari Pendu* (duo).

### 5.21 Les Jardins Pourrissants (cœur du Marais, Nv 35-50)

Ancien palais d'été englouti par la pourriture. Serres effondrées, fontaines de boue,
jardins suspendus à moitié écroulés, champs de fleurs rouges toxiques (dégâts sur la durée).
Parcours sur les **verrières** des serres (▦ verre qui casse).
**Tombeau** : 1. **Raccourcis** (4). **Boss** : *La Jardinière*.

### 5.22 Le Colisée des Cendres (Terres Cendrées, Nv 50-65)

Arène antique à moitié enfouie. En surface : arène et gradins (vagues d'ennemis). En
dessous : **hypogée** — couloirs à fauves, monte-charges en bois (⇄), cages, trappes au sol
qui s'ouvrent pendant les combats.
**Tombeau** : 1. **Raccourcis** (3). **Boss** : *Le Champion Éternel*.

### 5.23 Le Navire-Fantôme (Cimetière des Navires, Côte, Nv 20-35)

Un galion géant échoué sur les récifs, coupé en deux. On explore les ponts, cales,
cabines (tableaux de capitaines, lanternes). Le bateau **penche** : sols inclinés, objets qui
glissent. Parcours dans le gréement (mâts, cordages ✋ ⛓) jusqu'au nid-de-pie.
**Tombeau** : 1. **Raccourcis** (3) dont la planche qui relie les deux moitiés du navire.
**Boss** : *Le Capitaine Noyé*.

### 5.24 Le Fort du Gué-Noir (sud de la Vallée, Nv 15-25)

Petit château de rivière bâti **au-dessus d'une cascade** : la rivière Cendrée traverse le
fort. Roues à aubes, passerelles au-dessus de l'eau, cachots inondés, tour du seigneur.
Mini legacy dungeon de transition entre la vallée et le lac.
**Tombeau** : 1. **Raccourcis** (5). **Boss** : *Le Seigneur du Gué*.

---

## 6. Kits d'architecture et de décor

Pour éviter les « rectangles », tout bâtiment est assemblé à partir de **kits modulaires**
avec variations aléatoires (usure, décalage, rotation légère, morceaux manquants).

### 6.1 Kits par style

| Kit | Pièces | Utilisé dans |
|---|---|---|
| **Gothique** | voûtes d'ogives, arcs-boutants, piliers fasciculés, rosaces, vitraux, escaliers à vis, flèches | Panthéon, Cathédrale, Aurelia |
| **Rustique** | colombages, toits de chaume/tuiles, poutres, auvents, cheminées, clôtures | Ashenvale, Hautcol, Mirewatch |
| **Forteresse** | remparts crénelés, tours rondes, mâchicoulis, herses, ponts-levis | Fort de la Passe, Aurelia |
| **Glace** | blocs de glace translucides, stalactites, architecture prise dans la glace, cristaux | Citadelle de Givre, toundra |
| **Volcanique** | basalte, obsidienne, fer rouillé, chaînes, creusets, conduits de lave | Ashcrown, Terres Cendrées |
| **Grotte** | tubes de caverne, stalagmites, piliers naturels, champignons lumineux | Tous les dungeons souterrains |
| **Horlogerie** | engrenages, axes, pistons, cadrans, rivets | Beffroi, Aiguille |

### 6.2 Décor intérieur (nouveaux meshes à créer en priorité)

- **Tableaux** encadrés (portrait, paysage, bataille) — cadres dorés ou bois, toile en couleurs
- **Tapisseries** et **bannières** (`build_hanging_banner` existe)
- **Tapis** au sol
- **Lustres** (`build_chandelier` existe) + variante **lustre de cristal** et **lustre de fer**
- **Candélabres** sur pied, **bougies** (`build_candle_cluster`)
- **Torches murales** (`build_wall_torch_sconce`), **braseros** (`build_brazier`)
- Armures exposées, râteliers d'armes, boucliers muraux, trophées
- Étagères, livres empilés, parchemins, coffres, commodes, armoires
- Statues (entières et brisées), bustes, fontaines intérieures
- Toiles d'araignée, ossements, chaînes suspendues, cages (`build_hanging_cage`)

### 6.3 Décor extérieur

Arbres (chêne, pin, saule, mort, calciné, enneigé, + **bouleau** et **arbre géant** à créer),
buissons, fougères, herbes hautes, fleurs, roseaux, rochers moussus, troncs couchés, souches,
champignons, falaises, ruines (arches, murs bas, colonnes), clôtures, murets de pierre sèche,
panneaux, cairns, tombes, charrettes, tonneaux, moulins (à créer), ponts, puits, lanternes.

### 6.4 Lumière

- Toutes les sources de feu (torches, lustres, cheminées, braseros) sont des `PointLight` RT.
- **Budget** : 32 lumières actives max, triées par distance et importance ; les autres
  deviennent de l'éclairage émissif simple.
- Chaque région a sa lumière d'ambiance : bleu froid (nord), doré (vallée), vert (marais),
  rouge-orange (sud), violet étoilé (Tréfonds).

---

## 7. Bosses et répartition

| # | Boss | Lieu | Statut |
|---|---|---|---|
| 1 | Le Gardien du Seuil | Panthéon | Nouveau (mini-boss tutoriel) |
| 2 | Syrith, la Lame du Col | Fort de la Passe | Existant, déplacé |
| 3 | La Mère des Spores | Creux de la Canopée | Nouveau |
| 4 | Le Roi-Racine | Barrow des Racines | Nouveau |
| 5 | Le Gardien de la Lanterne | Phare | Nouveau |
| 6 | Vaelor, le Saint Noyé | Cathédrale Engloutie | Existant |
| 7 | Malakor, le Contremaître | Mines de Noirfer | Existant |
| 8 | Ferrum, l'Arch-Automate | Beffroi | Existant |
| 9 | Hivernelle, la Reine du Givre | Citadelle de Givre | **Nouveau, Grande Rune** |
| 10 | Ignis, Souverain de la Caldeira | Forteresse d'Ashcrown | Existant, **Grande Rune** |
| 11 | Aurelia, Matriarche du Chœur | Cité d'Aurelia | Existant, déplacée |
| 12 | Le Prince Sans Étoile | Tréfonds Cendrés | Nouveau (optionnel) |
| 13 | Le Forgeur Premier | Aiguille de Fer | Nouveau (final) |
| 14 | La Bête des Citernes | Citernes d'Ashenvale | Nouveau |
| 15 | L'Hydre des Écluses | Réseau des Aqueducs | Nouveau |
| 16 | Le Fontainier | Conduite de Fer (aqueducs) | Nouveau |
| 17 | Le Geôlier aux Mille Clés | Prison de l'Oubli | Nouveau |
| 18 | Le Roi Sans Couronne | Nécropole des Rois | Nouveau |
| 19 | L'Astronome Rêveur | Observatoire de Haute-Étoile | Nouveau |
| 20 | Dame Vesper et son Mari Pendu | Manoir Vesper | Nouveau (duo) |
| 21 | La Jardinière | Jardins Pourrissants | Nouveau |
| 22 | Le Champion Éternel | Colisée des Cendres | Nouveau |
| 23 | Le Capitaine Noyé | Navire-Fantôme | Nouveau |
| 24 | Le Seigneur du Gué | Fort du Gué-Noir | Nouveau |

Plus ~25 mini-boss de terrain (chevaliers sur les ponts, golems errants, dragons ? — à décider).

---

## 8. Chiffres cibles

| Élément | Actuel | Cible |
|---|---|---|
| Surface | 0,22 km² | 4 km² |
| Régions | 32 « zones » | 11 régions + 8 legacy dungeons + 9 gros dungeons + réseau d'aqueducs + 24 dungeons mineurs |
| Tombeaux (coffins) | 16 | ~65 (dont 10 en chambres de taverne) — peu nombreux **dans** les dungeons |
| Raccourcis | 18 | ~150 (dont 12 qui relient des régions par les aqueducs) |
| Bosses | 6 | 24 + ~25 mini-boss |
| Coffres | ~54 | ~350 |
| Tavernes / chambres | 3 | 10 |
| Villes / villages | 4 | 8 |

---

## 9. Plan d'implémentation par phases

Chaque phase est jouable et testée avant la suivante.

**Phase A — Fondations techniques**
1. Créer le module `world/`, déplacer les requêtes physiques de `world3d.rs` sans changer
   leur comportement.
2. Tuiles de 128 m + streaming + LOD de terrain + impostors lointains.
3. Masques de visibilité locaux par tuile ; sauvegarde à tailles variables + version de monde.
4. Prototype 4 tuiles avec perf mesurée (objectif : 60 fps en release).

**Phase B — Le terrain du monde entier** ✅ (voir §2.1.2)
1. Masques de régions, pipeline de génération §2.2, routes et rivières. *(érosion, trous de
   grottes et aplatissements de sites : à faire avec les bâtiments, phase C+)*
2. Scatter de végétation et de rochers par biome.
3. Brouillard et lumière par région. **Aucun bâtiment encore** : on peut marcher du
   Panthéon au volcan sur un vrai terrain.

**Phase C — Ouverture : Mont Hiémal** ✅ (code : `src/game/world_hiemal.rs`)
Panthéon, Col des Pèlerins, Monastère de Hautcol (1ʳᵉ taverne), Fort de la Passe.
C'est la **tranche verticale** qui fixe le niveau de qualité visuelle.
- **Panthéon du Miroir** (tombeau 16, départ avec `--open-world`) : rotonde en ruine sur un
  podium de 3,5 m, bassin-miroir et estrade, aile est (bibliothèque, fosse de 2,4 m à sauter,
  échelle pour remonter, bourse de cendres au fond), aile ouest (statues, piques au sol),
  parvis-balcon avec le *Gardien du Seuil* et le grand escalier vers le chemin.
- **Col des Pèlerins** : lacets balisés (braseros, poteaux), creux et chiens sur le chemin.
- **Monastère de Hautcol** : enceinte, clocher, puits, *Réfectoire du Pèlerin* (comptoir,
  cheminée, lustres) ; frère **Anselm** (PNJ 15) loue la chambre 3 pour 100 cendres, avec son
  tombeau-cercueil (tombeau 17).
- **Fort de la Passe** : barbacane, rempart ouest (rampe → chemin de ronde → échelle),
  herse intérieure (raccourci 19, levier côté cour, gardée par le *Capitaine de la Herse*),
  grande salle avec lustres et tombeau 18, cellules (raccourci 20), tour de guet,
  poterne est (18), monte-charge du donjon (21), porte dérobée de la grande salle (22).
  Boss **Syrith, Lame du Col** (emplacement de boss 6) dans la salle du trône à ciel ouvert ;
  sa mort lève la porte sud vers la vallée.
- Le chemin des pèlerins passe par les portes du fort ; un test marche du Panthéon au volcan
  (portes ouvertes) et un autre parcourt tous les trajets du Mont Hiémal.
- Moteur : un ennemi porte son propre `boss_slot` (même archétype dans plusieurs arènes) ;
  la géométrie posée sur le monde ouvert a sa propre couche de streaming ; sous un toit,
  l'ambiance passe à celle de la zone.

**Phase D — Vallée d'Ashenvale + kits rustiques et décor intérieur**
Ville d'Ashenvale, 2 tavernes, moulins, tours, dungeons mineurs 3-6, Aqueduc.

**Phase E — Nouvelles mécaniques de parcours**
Plateformes rotatives, niveaux d'eau/lave variables, rafales de vent, glace glissante,
chaînes de descente, wagonnet, tremplins.

**Phase F — Les deux châteaux-signatures**
Citadelle de Givre puis Forteresse d'Ashcrown (+ toundra et terres cendrées autour).

**Phase G — Le reste du monde**
Bois, Côte, Marais, Lac/Cathédrale, Plateau de Fer/Mines/Beffroi, Aurelia.

**Phase H — Fin de jeu**
Tréfonds Cendrés, Aiguille de Fer, boss final, équilibrage global.

**Tests** : les 186 tests E2E actuels dépendent des anciennes coordonnées. On garde les tests de
**systèmes** (combat, pièges, IA, inventaire) en les déplaçant dans une petite **arène de
test isolée**, et on écrit de nouveaux tests de **parcours** par dungeon (scripts
`e2e_tests/scripts/*.json` : « aller du tombeau A au boss B sans tomber à travers le sol »).

---

## 10. Décisions ouvertes

1. **Cycle jour/nuit** ? Énorme gain d'ambiance pour un monde ouvert, coût modéré (lumière
   du ciel + ennemis de nuit).
2. **Monture** (comme Torrent) ? Avec 4 km², à pied ça peut devenir long ; une monture
   change beaucoup le design (sauts doubles, distances).
3. **Garder les noms actuels** (Ashenvale, Mirewatch, Ironhearth, Frostfang, Ashcrown…) ou
   tout renommer ? Ce plan garde la plupart des noms existants.
4. **Taille réelle** : 2 km × 2 km est ambitieux pour un raytracer custom. Une version
   1,5 km × 1,5 km garde la même structure si les perfs ne suivent pas.
