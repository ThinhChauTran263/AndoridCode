(() => {
  const btn = document.getElementById("bump");
  let n = 0;
  if (btn) {
    btn.addEventListener("click", () => {
      n += 1;
      btn.textContent = `Bumped ${n}`;
    });
  }
})();
