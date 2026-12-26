/* Après chaque modification de ce fichier : python gen.py (sinon le navigateur le refuse).
   Tout ce qui change d'une version à l'autre est ici.
   Laisse url vide ("") et le bouton affiche « Téléchargement indisponible ». */
window.NEBULA = {
  nom: "Nebula Launcher",
  version: "1.43.0",
  depot: "https://github.com/nebulabeta/NebulaLauncher",
  // Avant cette heure, les boutons du .exe sont bloqués. Mets "" pour ouvrir tout de suite.
  ouverture: "2026-12-25T23:50:00+01:00",
  telechargements: [
    {
      nom: "Nebula Launcher",
      description: "Le launcher complet dans un seul fichier, avec le menu Zenix prêt à installer.",
      fichier: "NebulaLauncher.exe",
      url: "https://github.com/nebulabeta/NebulaLauncher/releases/download/v1.43.0/NebulaLauncher.exe",
      version: "1.43.0",
      taille: "31,4 Mo",
      systeme: "Windows",
      sha256: "cab3dc5306f55c78bbfb92af917ee5176b48f9f739e6a7bc35e364732cb22fb5"
    }
  ],
  source: "https://github.com/nebulabeta/NebulaLauncher/archive/refs/tags/v1.43.0.zip",
  captures: {
    accueil:    { image: "assets/accueil",    legende: "L'accueil reconnaît ta carte graphique et propose trois façons de jouer." },
    graphiques: { image: "assets/graphiques", legende: "Cinq profils calculés pour ta carte et ton écran. Rien n'est écrit avant « Appliquer »." },
    mods:       { image: "assets/mods",       legende: "Zenix s'installe d'un clic. Chaque fichier est contrôlé par son empreinte." },
    outils:     { image: "assets/outils",     legende: "Les chemins, le matériel détecté et l'état du PC en direct, au même endroit." }
  }
};
