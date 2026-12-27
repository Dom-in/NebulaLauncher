/* Après chaque modification de ce fichier : python gen.py (sinon le navigateur le refuse).
   Tout ce qui change d'une version à l'autre est ici.
   Laisse url vide ("") et le bouton affiche « Téléchargement indisponible ». */
window.NEBULA = {
  nom: "Nebula Launcher",
  version: "1.43.2",
  depot: "https://github.com/nebulabeta/NebulaLauncher",
  // Avant cette heure, les boutons du .exe sont bloqués. Mets "" pour ouvrir tout de suite.
  ouverture: "2026-12-25T23:50:00+01:00",
  telechargements: [
    {
      nom: "Nebula Launcher",
      description: "Le launcher complet dans un seul fichier, avec le bouton Installer DLSS dans Graphiques.",
      fichier: "NebulaLauncher.exe",
      url: "https://github.com/nebulabeta/NebulaLauncher/releases/download/v1.43.2/NebulaLauncher.exe",
      version: "1.43.2",
      taille: "31,4 Mo",
      systeme: "Windows",
      sha256: "95a558e83510dd8ec2d1febe4ab12a3789ca148a6e98388682a6728d60345d0b"
    }
  ],
  source: "https://github.com/nebulabeta/NebulaLauncher/archive/refs/tags/v1.43.2.zip",
  captures: {
    accueil:    { image: "assets/accueil",    legende: "L'accueil reconnaît ta carte graphique et propose trois façons de jouer." },
    graphiques: { image: "assets/graphiques", legende: "Cinq profils calculés pour ta carte et ton écran. Rien n'est écrit avant « Appliquer »." },
    mods:       { image: "assets/mods",       legende: "Zenix s'installe d'un clic. Chaque fichier est contrôlé par son empreinte." },
    outils:     { image: "assets/outils",     legende: "Les chemins, le matériel détecté et l'état du PC en direct, au même endroit." }
  }
};
