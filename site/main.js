const stageImg = document.getElementById('stage-img');
const tabs = document.querySelectorAll('.stage-controls .tab');
for (const tab of tabs) {
  tab.addEventListener('click', () => {
    for (const other of tabs) {
      other.classList.remove('is-active');
      other.setAttribute('aria-selected', 'false');
    }
    tab.classList.add('is-active');
    tab.setAttribute('aria-selected', 'true');
    if (stageImg instanceof HTMLImageElement && tab instanceof HTMLElement) {
      stageImg.src = tab.dataset.src ?? '';
      stageImg.alt = tab.dataset.alt ?? '';
    }
  });
}

const copyBtn = document.getElementById('copy-cli');
const cliCode = document.getElementById('cli-code');
if (copyBtn && cliCode) {
  copyBtn.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(cliCode.innerText.trim());
      copyBtn.textContent = 'Copied';
      setTimeout(() => {
        copyBtn.textContent = 'Copy';
      }, 1600);
    } catch (err) {
      console.warn('Clipboard copy failed:', err);
      copyBtn.textContent = 'Copy failed';
    }
  });
}
