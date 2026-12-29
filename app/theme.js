// kabel — thème de l'interface, chargé en tête de page (script classique synchrone, CSP script-src 'self') :
// pose data-theme="light|dark" sur <html> avant le premier rendu (aucun flash). Préférence mémorisée dans
// localStorage « kabel.theme » : auto (défaut, suit le système et ses changements en direct), clair ou sombre.
// L'interface (À propos › Thème) écrit la préférence puis émet l'événement « kabel-theme ».
(function () {
  var CLE = 'kabel.theme';
  var d = document.documentElement;
  var mq = window.matchMedia ? window.matchMedia('(prefers-color-scheme: light)') : null;
  function pref() {
    try {
      var v = localStorage.getItem(CLE);
      return v === 'clair' || v === 'sombre' ? v : 'auto';
    } catch (e) { return 'auto'; }
  }
  function appliquer() {
    var p = pref();
    var clair = p === 'clair' || (p === 'auto' && !!(mq && mq.matches));
    d.setAttribute('data-theme', clair ? 'light' : 'dark');
    d.setAttribute('data-theme-pref', p);
    d.style.colorScheme = clair ? 'light' : 'dark';
  }
  appliquer();
  if (mq) {
    if (mq.addEventListener) mq.addEventListener('change', appliquer);
    else if (mq.addListener) mq.addListener(appliquer);
  }
  window.addEventListener('storage', function (e) { if (e.key === CLE) appliquer(); });
  window.addEventListener('kabel-theme', appliquer);
})();
