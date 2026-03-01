// Mixer / Classic switch. Every `.ui-tabs` block holds one `.ui-tab` per
// interface (`data-ui="mixer"` or `data-ui="classic"`). The choice applies to
// every block on every page and is remembered in this browser. Without
// JavaScript, or when printing, both versions stay visible.
(function () {
  "use strict";
  var KEY = "rfp-docs-ui";
  var LABELS = { mixer: "Mixer", classic: "Classic" };

  function load() {
    // A link can pick the layout: ?ui=classic or ?ui=mixer.
    var requested = new URLSearchParams(window.location.search).get("ui");
    if (requested === "classic" || requested === "mixer") {
      save(requested);
      return requested;
    }
    try {
      var value = window.localStorage.getItem(KEY);
      return value === "classic" ? "classic" : "mixer";
    } catch (e) {
      return "mixer";
    }
  }

  function save(value) {
    try {
      window.localStorage.setItem(KEY, value);
    } catch (e) {
      /* storage blocked: the choice lasts for this page only */
    }
  }

  function apply(choice) {
    document.querySelectorAll(".ui-tabs").forEach(function (block) {
      block.querySelectorAll(":scope > .ui-tab").forEach(function (tab) {
        tab.classList.toggle("active", tab.dataset.ui === choice);
      });
      block.querySelectorAll(":scope > .ui-tab-bar button").forEach(function (button) {
        var selected = button.dataset.ui === choice;
        button.classList.toggle("active", selected);
        button.setAttribute("aria-pressed", selected ? "true" : "false");
      });
    });
  }

  function init() {
    var blocks = document.querySelectorAll(".ui-tabs");
    if (!blocks.length) return;
    document.documentElement.classList.add("ui-tabs-js");
    blocks.forEach(function (block) {
      var bar = document.createElement("div");
      bar.className = "ui-tab-bar";
      bar.setAttribute("role", "group");
      bar.setAttribute("aria-label", "Interface layout");
      block.querySelectorAll(":scope > .ui-tab").forEach(function (tab) {
        var button = document.createElement("button");
        button.type = "button";
        button.dataset.ui = tab.dataset.ui;
        button.textContent = LABELS[tab.dataset.ui] || tab.dataset.ui;
        button.addEventListener("click", function () {
          // Keep the clicked block in place while blocks above it change height.
          var before = block.getBoundingClientRect().top;
          save(tab.dataset.ui);
          apply(tab.dataset.ui);
          window.scrollBy(0, block.getBoundingClientRect().top - before);
        });
        bar.appendChild(button);
      });
      block.insertBefore(bar, block.firstChild);
    });
    apply(load());
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
