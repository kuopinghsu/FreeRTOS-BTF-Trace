function btfToggleReportTheme() {
  var root = document.documentElement;
  var cur = root.getAttribute('data-theme');
  if (!cur) {
    cur = (window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches)
      ? 'dark' : 'light';
  }
  var next = cur === 'dark' ? 'light' : 'dark';
  root.setAttribute('data-theme', next);
  try { localStorage.setItem('btfviewer-report-theme', next); } catch (e) {}
  btfSyncThemeToggleLabel();
}
function btfSyncThemeToggleLabel() {
  var root = document.documentElement;
  var explicit = root.getAttribute('data-theme');
  var dark = explicit
    ? explicit === 'dark'
    : !!(window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches);
  var btn = document.querySelector('.theme-toggle');
  if (btn) btn.textContent = dark ? '☀ Light' : '☾ Dark';
}
document.addEventListener('DOMContentLoaded', btfSyncThemeToggleLabel);
if (window.matchMedia) {
  try {
    window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', function () {
      if (!document.documentElement.getAttribute('data-theme')) btfSyncThemeToggleLabel();
    });
  } catch (e) {}
}