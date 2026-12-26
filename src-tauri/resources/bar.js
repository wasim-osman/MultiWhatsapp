/* MultiWhatsapp account bar, injected into every WhatsApp Web page.
 *
 * The bar lives inside the page (fixed at the top) so its menus and dialogs
 * get the full viewport — the main window is just a stack of these pages, one
 * per account, each with its own persistent web data store.
 */
(function () {
  if (window.__MW_BAR__) return;
  window.__MW_BAR__ = true;

  var invoke = function (cmd, args) {
    var i = window.__TAURI_INTERNALS__;
    if (!i || !i.invoke) return Promise.resolve(null);
    return i.invoke(cmd, args || {});
  };

  var BAR_HEIGHT = 40;
  var state = { accounts: [], active: null };
  var mounted = false;

  var CSS = [
    "#mw-bar{position:fixed;top:0;left:0;right:0;height:" + BAR_HEIGHT + "px;display:flex;align-items:center;gap:6px;padding:0 10px 0 80px;background:#202c33;border-bottom:1px solid #2a3942;z-index:2147483647;font:13px -apple-system,system-ui,sans-serif;color:#e9edef;user-select:none}",
    "#mw-bar .pill{display:inline-flex;align-items:center;gap:7px;max-width:180px;height:28px;padding:0 12px;border:0;border-radius:14px;background:transparent;color:#8696a0;font:inherit;font-weight:500;cursor:pointer;white-space:nowrap}",
    "#mw-bar .pill:hover{background:#2a3942;color:#e9edef}",
    "#mw-bar .pill.active{background:#00a884;color:#fff}",
    "#mw-bar .pill .nm{overflow:hidden;text-overflow:ellipsis}",
    "#mw-bar .pill .bd{min-width:16px;height:16px;padding:0 4px;border-radius:8px;background:#fff;color:#00a884;font-size:10px;font-weight:700;line-height:16px;text-align:center}",
    "#mw-bar .add{width:28px;height:28px;flex:0 0 28px;margin-left:auto;border:0;border-radius:50%;background:transparent;color:#8696a0;font-size:18px;line-height:1;cursor:pointer}",
    "#mw-bar .add:hover{background:#2a3942;color:#e9edef}",
    "#mw-menu{position:fixed;top:" + BAR_HEIGHT + "px;z-index:2147483647;min-width:150px;padding:6px;border-radius:0 0 10px 10px;background:#233138;box-shadow:0 8px 24px rgba(0,0,0,.45)}",
    "#mw-menu button{display:block;width:100%;padding:8px 10px;border:0;border-radius:6px;background:transparent;color:#e9edef;font:inherit;font-size:13px;text-align:left;cursor:pointer}",
    "#mw-menu button:hover{background:#2a3942}",
    "#mw-menu button.danger{color:#f15c6d}",
    "#mw-overlay{position:fixed;inset:0;z-index:2147483648;display:flex;align-items:center;justify-content:center;background:rgba(0,0,0,.45)}",
    "#mw-card{min-width:320px;max-width:420px;padding:16px;border-radius:12px;background:#233138;box-shadow:0 12px 32px rgba(0,0,0,.5);color:#e9edef}",
    "#mw-card h2{margin:0 0 8px;font-size:15px;font-weight:600}",
    "#mw-card p{margin:0 0 12px;font-size:13px;color:#8696a0}",
    "#mw-card input{width:100%;margin-bottom:12px;padding:8px 10px;border:1px solid #2a3942;border-radius:8px;background:#111b21;color:#e9edef;font:inherit;font-size:13px;box-sizing:border-box}",
    "#mw-card input:focus{outline:2px solid #00a884;outline-offset:-1px}",
    "#mw-card .row{display:flex;justify-content:flex-end;gap:8px}",
    "#mw-card .row button{padding:7px 14px;border:0;border-radius:8px;background:transparent;color:#e9edef;font:inherit;font-size:13px;cursor:pointer}",
    "#mw-card .row button:hover{background:#2a3942}",
    "#mw-card .row button.primary{background:#00a884;color:#fff}",
    /* Push WhatsApp's own UI below the bar. */
    "#app{margin-top:" + BAR_HEIGHT + "px!important;height:calc(100% - " + BAR_HEIGHT + "px)!important}",
  ].join("\n");

  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  }

  var bar, tabsEl, addEl, menuEl;

  function mount() {
    if (mounted || !document.body) return;
    mounted = true;

    var style = el("style");
    style.id = "mw-style";
    style.textContent = CSS;
    document.head.appendChild(style);

    bar = el("div");
    bar.id = "mw-bar";
    tabsEl = el("nav");
    tabsEl.style.cssText = "display:flex;align-items:center;gap:6px;flex:1;overflow-x:auto;scrollbar-width:none";
    addEl = el("button", "add", "+");
    addEl.type = "button";
    addEl.title = "Add account";
    addEl.addEventListener("click", addAccount);
    bar.appendChild(tabsEl);
    bar.appendChild(addEl);
    document.body.appendChild(bar);

    menuEl = el("div");
    menuEl.id = "mw-menu";
    menuEl.hidden = true;
    document.body.appendChild(menuEl);

    refresh();
    setInterval(refresh, 2000);
  }

  function refresh() {
    invoke("app_state").then(function (next) {
      if (!next) return;
      state = next;
      render();
    }).catch(function () {});
  }

  function render() {
    tabsEl.replaceChildren();
    state.accounts.forEach(function (account) {
      var pill = el("button", "pill" + (account.id === state.active ? " active" : ""));
      pill.type = "button";
      pill.title = account.name + (account.unread ? " — " + account.unread + " unread" : "");
      pill.appendChild(el("span", "nm", account.name));
      if (account.unread > 0) {
        pill.appendChild(el("span", "bd", account.unread > 99 ? "99+" : String(account.unread)));
      }
      pill.addEventListener("click", function () {
        if (state.active === account.id) openMenu(account.id, pill.getBoundingClientRect().left);
        else switchTo(account.id);
      });
      pill.addEventListener("contextmenu", function (e) {
        e.preventDefault();
        openMenu(account.id, e.clientX);
      });
      tabsEl.appendChild(pill);
    });
  }

  function switchTo(id) {
    hideMenu();
    invoke("switch_account", { id: id }).then(function (next) {
      if (next) { state = next; render(); }
    }).catch(function () {});
  }

  function addAccount() {
    hideMenu();
    invoke("add_account", { name: null }).catch(function (err) {
      errorDialog(err);
    });
  }

  function openMenu(id, x) {
    menuEl.replaceChildren();
    var rename = el("button", null, "Rename");
    rename.addEventListener("click", function () { renameAccount(id); });
    var remove = el("button", "danger", "Remove");
    remove.addEventListener("click", function () { removeAccount(id); });
    menuEl.appendChild(rename);
    menuEl.appendChild(remove);
    menuEl.hidden = false;
    var width = menuEl.offsetWidth;
    menuEl.style.left = Math.min(Math.max(0, x), window.innerWidth - width) + "px";
  }

  function hideMenu() {
    if (menuEl) menuEl.hidden = true;
  }

  function dialog(opts) {
    return new Promise(function (resolve) {
      var overlay = el("div");
      overlay.id = "mw-overlay";
      var card = el("div");
      card.id = "mw-card";
      card.appendChild(el("h2", null, opts.title));
      if (opts.message) card.appendChild(el("p", null, opts.message));
      var field = null;
      if (opts.input !== undefined) {
        field = document.createElement("input");
        field.type = "text";
        field.value = opts.input;
        card.appendChild(field);
      }
      var row = el("div", "row");
      var cancel = el("button", null, opts.cancelText || "Cancel");
      var ok = null;
      if (opts.okText !== "") {
        ok = el("button", "primary", opts.okText || "OK");
      }
      row.appendChild(cancel);
      if (ok) row.appendChild(ok);
      card.appendChild(row);
      overlay.appendChild(card);
      document.body.appendChild(overlay);

      function finish(value) {
        overlay.remove();
        resolve(value);
      }
      cancel.addEventListener("click", function () { finish(null); });
      if (ok) ok.addEventListener("click", function () { finish(field ? field.value : true); });
      overlay.addEventListener("click", function (e) { if (e.target === overlay) finish(null); });
      document.addEventListener("keydown", function onKey(e) {
        if (e.key === "Escape") { document.removeEventListener("keydown", onKey); finish(null); }
        else if (e.key === "Enter" && field) { document.removeEventListener("keydown", onKey); finish(field.value); }
      });
      (field || ok || cancel).focus();
      if (field) field.select();
    });
  }

  function errorDialog(err) {
    dialog({
      title: "Something went wrong",
      message: String(err && err.message ? err.message : err),
      cancelText: "Close",
      okText: "",
    });
  }

  function renameAccount(id) {
    hideMenu();
    var account = state.accounts.find(function (a) { return a.id === id; });
    if (!account) return;
    dialog({ title: "Account name", input: account.name }).then(function (name) {
      if (name === null) return;
      invoke("rename_account", { id: id, name: name }).then(function (next) {
        if (next) { state = next; render(); }
      }).catch(errorDialog);
    });
  }

  function removeAccount(id) {
    hideMenu();
    var account = state.accounts.find(function (a) { return a.id === id; });
    if (!account) return;
    dialog({
      title: 'Remove "' + account.name + '"?',
      message: "It will be logged out on this device and its session data wiped.",
      okText: "Remove",
      cancelText: "Keep",
    }).then(function (ok) {
      if (!ok) return;
      invoke("remove_account", { id: id }).then(function (next) {
        if (next) { state = next; render(); }
      }).catch(errorDialog);
    });
  }

  // Cmd/Ctrl+1..9 switches accounts, like browser tabs.
  document.addEventListener("keydown", function (e) {
    if (!(e.metaKey || e.ctrlKey) || e.shiftKey || e.altKey) return;
    if (e.key < "1" || e.key > "9") return;
    var index = parseInt(e.key, 10) - 1;
    invoke("switch_index", { index: index }).then(function (r) {
      if (r && r.switched) refresh();
    });
  }, true);

  // Report our document title for the unread badge ((N) WhatsApp).
  function reportTitle() {
    if (document.title) invoke("report_title", { title: document.title }).catch(function () {});
  }
  setInterval(reportTitle, 3000);

  if (document.body) mount();
  else document.addEventListener("DOMContentLoaded", mount, { once: true });
})();