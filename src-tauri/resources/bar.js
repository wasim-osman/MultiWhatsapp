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

  var BAR_HEIGHT = 44;
  var MONO = 'ui-monospace,SFMono-Regular,Menlo,Consolas,monospace';
  var state = { accounts: [], active: null };
  var mounted = false;

  var CSS = [
    "#mw-bar{position:fixed;top:0;left:0;right:0;height:" + BAR_HEIGHT + "px;box-sizing:border-box;display:flex;align-items:center;gap:6px;padding:0 12px 0 84px;background:repeating-linear-gradient(90deg,rgba(255,255,255,.016) 0 1px,transparent 1px 3px),linear-gradient(180deg,#394349 0%,#2b3338 48%,#22292d 100%);border-bottom:1px solid #12171a;box-shadow:inset 0 1px 0 rgba(255,255,255,.11),inset 0 -1px 0 rgba(0,0,0,.55),0 2px 8px rgba(0,0,0,.38);z-index:2147483647;font:" + "12px " + MONO + ";color:#d6e0e4;user-select:none}",
    "#mw-bar::before{content:'';position:absolute;left:76px;top:7px;bottom:7px;width:1px;background:#14191c;box-shadow:1px 0 0 rgba(255,255,255,.07)}",
    "#mw-bar .tabs{display:flex;align-items:center;gap:6px;flex:0 1 auto;overflow-x:auto;scrollbar-width:none;height:100%}",
    "#mw-bar .tabs::-webkit-scrollbar{display:none}",
    "#mw-bar .pill{flex:0 0 132px;width:132px;height:28px;box-sizing:border-box;display:flex;align-items:center;gap:7px;padding:0 8px;border:1px solid #4b565d;border-radius:2px;background:linear-gradient(180deg,#353e44,#283035);box-shadow:inset 0 1px 0 rgba(255,255,255,.07);color:#b7c3c9;font:600 11px " + MONO + ";letter-spacing:.03em;cursor:pointer;text-align:left}",
    "#mw-bar .pill:hover{border-color:#6c7b83;background:linear-gradient(180deg,#3e484f,#2f383d);color:#e8f0f2}",
    "#mw-bar .pill.active{border-color:#3ad4ad;background:linear-gradient(180deg,#00a884,#00856b);color:#fff;box-shadow:inset 0 1px 0 rgba(255,255,255,.28),0 0 0 1px rgba(0,168,132,.22)}",
    "#mw-bar .pill .led{flex:0 0 6px;width:6px;height:6px;border-radius:50%;background:#4d5a61;box-shadow:inset 0 1px 1px rgba(0,0,0,.6)}",
    "#mw-bar .pill.active .led{background:#c6ffee;box-shadow:0 0 5px #9effe2}",
    "#mw-bar .pill .nm{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}",
    "#mw-bar .pill .bd{flex:0 0 auto;min-width:18px;height:16px;box-sizing:border-box;padding:0 4px;border:1px solid #1b2024;border-radius:2px;background:#f0a83c;color:#1b2024;font:700 10px/14px " + MONO + ";text-align:center}",
    "#mw-bar .pill.active .bd{background:#12211d;border-color:#3ad4ad;color:#c6ffee}",
    "#mw-bar .add{flex:0 0 28px;width:28px;height:28px;margin-left:2px;border:1px solid #4b565d;border-radius:2px;background:linear-gradient(180deg,#353e44,#283035);box-shadow:inset 0 1px 0 rgba(255,255,255,.07);color:#c4d0d6;font:600 17px/1 " + MONO + ";cursor:pointer}",
    "#mw-bar .add:hover{border-color:#6c7b83;background:linear-gradient(180deg,#3e484f,#2f383d);color:#fff}",
    "#mw-status{margin-left:auto;flex:0 0 auto;display:flex;align-items:center;gap:7px;height:24px;box-sizing:border-box;padding:0 9px;border:1px solid #3d474d;border-radius:2px;background:linear-gradient(180deg,#232a2e,#1c2225);box-shadow:inset 0 1px 0 rgba(255,255,255,.05);color:#8b9aa1;font:600 10px " + MONO + ";letter-spacing:.1em;white-space:nowrap}",
    "#mw-status .s-led{width:6px;height:6px;border-radius:50%;background:#3ad4ad;box-shadow:0 0 5px rgba(58,212,173,.7)}",
    "#mw-menu{position:fixed;top:" + BAR_HEIGHT + "px;z-index:2147483647;min-width:150px;padding:4px;border:1px solid #4b565d;border-radius:2px;background:linear-gradient(180deg,#2c353a,#22292d);box-shadow:0 10px 28px rgba(0,0,0,.55),inset 0 1px 0 rgba(255,255,255,.07)}",
    "#mw-menu .mh{padding:6px 8px 5px;margin-bottom:3px;border-bottom:1px solid #3d474d;color:#7f8e96;font:600 9px " + MONO + ";letter-spacing:.1em;text-transform:uppercase;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}",
    "#mw-menu button{display:block;width:100%;padding:7px 9px;border:0;border-radius:2px;background:transparent;color:#d5dfe3;font:600 10px " + MONO + ";letter-spacing:.08em;text-transform:uppercase;text-align:left;cursor:pointer}",
    "#mw-menu button:hover{background:#364147;color:#fff}",
    "#mw-menu button.danger{color:#ff7b7b}",
    "#mw-overlay{position:fixed;inset:0;z-index:2147483648;display:flex;align-items:center;justify-content:center;background:rgba(8,12,14,.62)}",
    "#mw-card{width:340px;box-sizing:border-box;border:1px solid #4b565d;border-radius:3px;background:linear-gradient(180deg,#30393f,#22292d);box-shadow:0 16px 40px rgba(0,0,0,.6),inset 0 1px 0 rgba(255,255,255,.08);color:#e3eaed}",
    "#mw-card .ch{padding:10px 14px;border-bottom:1px solid #3d474d;background:linear-gradient(90deg,rgba(0,168,132,.18),transparent);font:700 11px " + MONO + ";letter-spacing:.1em;text-transform:uppercase;color:#e9f2f2}",
    "#mw-card .cb{padding:14px}",
    "#mw-card p{margin:0 0 12px;font:12px/1.5 " + MONO + ";color:#9aa8b0}",
    "#mw-card input{width:100%;margin-bottom:14px;padding:8px 10px;box-sizing:border-box;border:1px solid #465159;border-radius:2px;background:#151b1e;box-shadow:inset 0 1px 3px rgba(0,0,0,.5);color:#e3eaed;font:12px " + MONO + "}",
    "#mw-card input:focus{outline:1px solid #00a884;border-color:#00a884}",
    "#mw-card .row{display:flex;justify-content:flex-end;gap:8px}",
    "#mw-card .row button{padding:7px 14px;border:1px solid #4b565d;border-radius:2px;background:linear-gradient(180deg,#353e44,#283035);color:#d5dfe3;font:600 10px " + MONO + ";letter-spacing:.08em;text-transform:uppercase;cursor:pointer}",
    "#mw-card .row button:hover{border-color:#6c7b83;color:#fff}",
    "#mw-card .row button.primary{border-color:#3ad4ad;background:linear-gradient(180deg,#00a884,#00856b);color:#fff}",
    /* Push WhatsApp's own UI below the bar. */
    "#app{margin-top:" + BAR_HEIGHT + "px!important;height:calc(100% - " + BAR_HEIGHT + "px)!important}",
  ].join("\n");

  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  }

  var bar, tabsEl, addEl, statusEl, menuEl;
  var pills = {};
  var listSig = null;
  var activeSig = null;
  var pendingSwitch = false;

  function mount() {
    if (mounted || !document.body) return;
    mounted = true;

    var style = el("style");
    style.id = "mw-style";
    style.textContent = CSS;
    document.head.appendChild(style);

    bar = el("div");
    bar.id = "mw-bar";
    tabsEl = el("div", "tabs");
    addEl = el("button", "add", "+");
    addEl.type = "button";
    addEl.title = "Add account";
    addEl.addEventListener("click", addAccount);
    statusEl = el("div");
    statusEl.id = "mw-status";
    statusEl.appendChild(el("span", "s-led"));
    statusEl.appendChild(el("span", "st-txt", "CH --"));
    bar.appendChild(tabsEl);
    bar.appendChild(addEl);
    bar.appendChild(statusEl);
    document.body.appendChild(bar);

    menuEl = el("div");
    menuEl.id = "mw-menu";
    menuEl.hidden = true;
    document.body.appendChild(menuEl);

    document.addEventListener("click", function (e) {
      if (!menuEl.contains(e.target) && !bar.contains(e.target)) hideMenu();
    });

    refresh();
    setInterval(refresh, 2000);
  }

  function refresh() {
    invoke("app_state").then(function (next) {
      if (!next) return;
      // Never let a periodic poll overwrite an optimistic highlight while a
      // switch command is still in flight.
      if (pendingSwitch && next.active !== state.active) return;
      setState(next);
    }).catch(function () {});
  }

  function setState(next) {
    state = next;
    render();
  }

  // Rebuild the tab row only when the account list/names/unreads change; an
  // active-tab change just flips classes in place, so clicks highlight at once.
  function render() {
    var active = String(state.active || "");
    var sig = state.accounts.map(function (a) {
      return a.id + ":" + a.name + ":" + (a.unread || 0);
    }).join("\u0001");

    if (sig === listSig) {
      if (active !== activeSig) {
        Object.keys(pills).forEach(function (id) {
          pills[id].classList.toggle("active", id === active);
        });
        activeSig = active;
      }
    } else {
      listSig = sig;
      activeSig = active;
      pills = {};
      tabsEl.replaceChildren();
      state.accounts.forEach(function (account) {
        var pill = el("button", "pill" + (account.id === active ? " active" : ""));
        pill.type = "button";
        pill.title = account.name + (account.unread ? " — " + account.unread + " unread" : "");
        pill.appendChild(el("span", "led"));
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
        pills[account.id] = pill;
        tabsEl.appendChild(pill);
      });
    }

    var idx = state.accounts.findIndex(function (a) { return a.id === active; });
    var count = state.accounts.length;
    var txt = statusEl.querySelector(".st-txt");
    txt.textContent = "CH " + (idx >= 0 ? String(idx + 1).padStart(2, "0") : "--") +
      "/" + String(count).padStart(2, "0");
  }

  function switchTo(id) {
    hideMenu();
    var prev = state.active;
    pendingSwitch = true;
    setState(Object.assign({}, state, { active: id }));
    invoke("switch_account", { id: id }).then(function (next) {
      pendingSwitch = false;
      if (next) setState(next); else refresh();
    }).catch(function (err) {
      pendingSwitch = false;
      setState(Object.assign({}, state, { active: prev }));
      errorDialog(err);
    });
  }

  function addAccount() {
    hideMenu();
    invoke("add_account", { name: null }).catch(function (err) {
      errorDialog(err);
    });
  }

  function openMenu(id, x) {
    var account = state.accounts.find(function (a) { return a.id === id; });
    menuEl.replaceChildren();
    menuEl.appendChild(el("div", "mh", account ? account.name : id));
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
      card.appendChild(el("div", "ch", opts.title));
      var body = el("div", "cb");
      if (opts.message) body.appendChild(el("p", null, opts.message));
      var field = null;
      if (opts.input !== undefined) {
        field = document.createElement("input");
        field.type = "text";
        field.value = opts.input;
        body.appendChild(field);
      }
      var row = el("div", "row");
      var cancel = el("button", null, opts.cancelText || "Cancel");
      var ok = null;
      if (opts.okText !== "") {
        ok = el("button", "primary", opts.okText || "OK");
      }
      row.appendChild(cancel);
      if (ok) row.appendChild(ok);
      body.appendChild(row);
      card.appendChild(body);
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
      title: "Fault",
      message: String(err && err.message ? err.message : err),
      cancelText: "Close",
      okText: "",
    });
  }

  function renameAccount(id) {
    hideMenu();
    var account = state.accounts.find(function (a) { return a.id === id; });
    if (!account) return;
    dialog({ title: "Rename account", input: account.name }).then(function (name) {
      if (name === null) return;
      invoke("rename_account", { id: id, name: name }).then(function (next) {
        if (next) setState(next);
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
        if (next) setState(next);
      }).catch(errorDialog);
    });
  }

  // Cmd/Ctrl+1..9 switches accounts, like browser tabs.
  document.addEventListener("keydown", function (e) {
    if (!(e.metaKey || e.ctrlKey) || e.shiftKey || e.altKey) return;
    if (e.key < "1" || e.key > "9") return;
    var index = parseInt(e.key, 10) - 1;
    var target = state.accounts[index];
    if (!target) return;
    var prev = state.active;
    pendingSwitch = true;
    setState(Object.assign({}, state, { active: target.id }));
    invoke("switch_index", { index: index }).then(function (r) {
      pendingSwitch = false;
      if (r && r.switched) setState(Object.assign({}, state, { active: r.id || target.id }));
      else setState(Object.assign({}, state, { active: prev }));
    }).catch(function () {
      pendingSwitch = false;
      setState(Object.assign({}, state, { active: prev }));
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
