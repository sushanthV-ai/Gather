/* Gather — Minimal progressive enhancement (no tracking, no dependencies). */
(function () {
  "use strict";

  // 1. Copy-to-clipboard buttons: data-copy="#input-id" or data-copy-text="..."
  document.addEventListener("click", function (ev) {
    var btn = ev.target.closest("[data-copy], [data-copy-text]");
    if (!btn) return;

    var text = btn.getAttribute("data-copy-text");
    if (!text) {
      var selector = btn.getAttribute("data-copy");
      var target = selector ? document.querySelector(selector) : null;
      if (target) {
        text = "value" in target ? target.value : target.textContent;
      }
    }
    if (!text) return;

    var original = btn.textContent;
    function showDone() {
      btn.textContent = "Copied!";
      btn.disabled = true;
      setTimeout(function () {
        btn.textContent = original;
        btn.disabled = false;
      }, 1500);
    }

    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(showDone).catch(fallbackCopy);
    } else {
      fallbackCopy();
    }

    function fallbackCopy() {
      var ta = document.createElement("textarea");
      ta.value = text;
      ta.setAttribute("readonly", "");
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      try {
        document.execCommand("copy");
        showDone();
      } finally {
        document.body.removeChild(ta);
      }
    }
  });

  // 2. Confirm dialogs on destructive forms: form[data-confirm]
  document.addEventListener("submit", function (ev) {
    var form = ev.target.closest("form[data-confirm]");
    if (!form) return;
    var msg = form.getAttribute("data-confirm");
    if (msg && !window.confirm(msg)) {
      ev.preventDefault();
    }
  });

  // 3. /new page: toggle Fixed Date vs Date Poll sections cleanly
  var modeInputs = document.querySelectorAll('input[name="mode"]');
  var fixedSection = document.getElementById("mode-fixed-fields");
  var pollSection = document.getElementById("mode-poll-fields");

  function syncModeSections() {
    if (!fixedSection || !pollSection || !modeInputs.length) return;
    var selected = "fixed";
    modeInputs.forEach(function (inp) {
      if (inp.checked) selected = inp.value;
    });
    if (selected === "poll") {
      fixedSection.classList.add("helper-hidden");
      pollSection.classList.remove("helper-hidden");
    } else {
      fixedSection.classList.remove("helper-hidden");
      pollSection.classList.add("helper-hidden");
    }
  }

  if (modeInputs.length && fixedSection && pollSection) {
    modeInputs.forEach(function (inp) {
      inp.addEventListener("change", syncModeSections);
    });
    syncModeSections();
  }

  // 4. /new page: live theme preview swatches
  var themeInputs = document.querySelectorAll("[data-theme-preview]");
  themeInputs.forEach(function (inp) {
    inp.addEventListener("change", function () {
      if (inp.checked) {
        document.body.setAttribute("data-theme", inp.value);
      }
    });
  });

  // 5. /new page: helper to append a formatted slot line into poll_slots_text
  var addSlotBtn = document.getElementById("add-slot-btn");
  if (addSlotBtn) {
    var builder = document.getElementById("slot-builder");
    if (builder) builder.classList.remove("helper-hidden");

    addSlotBtn.addEventListener("click", function () {
      var dtInput = document.getElementById("slot-builder-dt");
      var labelInput = document.getElementById("slot-builder-label");
      var textarea = document.getElementById("poll_slots_text");
      if (!dtInput || !textarea) return;

      var dt = (dtInput.value || "").trim();
      var label = labelInput ? (labelInput.value || "").trim() : "";
      if (!dt) {
        dtInput.focus();
        return;
      }

      var line = label ? dt + " | " + label : dt;
      var cur = textarea.value.trim();
      textarea.value = cur ? cur + "\n" + line : line;
      dtInput.value = "";
      if (labelInput) labelInput.value = "";
      dtInput.focus();
    });
  }
})();
