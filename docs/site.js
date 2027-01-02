(() => {
  'use strict';

  const root = document.documentElement;
  const meta = document.getElementById('meta-theme-color');
  const toggle = document.getElementById('theme-toggle');
  const themeImages = Array.from(document.querySelectorAll('img[data-light-src][data-dark-src]'));
  const META_COLORS = { light: '#f6f7fb', dark: '#070a13' };

  const readStored = () => {
    try { return localStorage.getItem('qcin-theme'); } catch (e) { return null; }
  };
  const saveTheme = (theme) => {
    try { localStorage.setItem('qcin-theme', theme); } catch (e) {}
  };

  function applyTheme(theme, persist) {
    const t = theme === 'dark' ? 'dark' : 'light';
    root.dataset.theme = t;
    if (persist) saveTheme(t);
    if (meta) meta.setAttribute('content', META_COLORS[t]);
    if (toggle) {
      const next = t === 'dark' ? 'light' : 'dark';
      const label = next === 'dark' ? '切换到深色主题' : '切换到浅色主题';
      toggle.setAttribute('aria-label', label);
      toggle.setAttribute('title', label);
      toggle.setAttribute('aria-pressed', String(t === 'dark'));
    }
    themeImages.forEach((img) => {
      const wanted = t === 'dark' ? img.dataset.darkSrc : img.dataset.lightSrc;
      if (wanted && img.getAttribute('src') !== wanted) img.setAttribute('src', wanted);
    });
  }

  applyTheme(root.dataset.theme === 'dark' ? 'dark' : 'light', false);

  // Preload alternate artwork so theme switching is instant.
  const preloaded = new Set();
  themeImages.forEach((img) => {
    const alt = img.getAttribute('src') === img.dataset.darkSrc ? img.dataset.lightSrc : img.dataset.darkSrc;
    if (alt && !preloaded.has(alt)) {
      preloaded.add(alt);
      const pre = new Image();
      pre.src = alt;
    }
  });

  if (toggle) {
    toggle.addEventListener('click', () => {
      applyTheme(root.dataset.theme === 'dark' ? 'light' : 'dark', true);
    });
  }

  const media = window.matchMedia('(prefers-color-scheme: dark)');
  const onSchemeChange = (event) => {
    if (!readStored()) applyTheme(event.matches ? 'dark' : 'light', false);
  };
  if (media.addEventListener) media.addEventListener('change', onSchemeChange);
  else if (media.addListener) media.addListener(onSchemeChange);

  // Copy buttons with clipboard fallback.
  document.querySelectorAll('.copy-btn').forEach((button) => {
    const target = document.getElementById(button.dataset.copy);
    const label = button.querySelector('.copy-label') || button;
    const defaultLabel = label.textContent;
    let timer;
    button.addEventListener('click', async () => {
      if (!target) return;
      const text = target.textContent.trim();
      let copied = false;
      try {
        if (navigator.clipboard && window.isSecureContext) {
          await navigator.clipboard.writeText(text);
          copied = true;
        }
      } catch (e) {}
      if (!copied) {
        const area = document.createElement('textarea');
        area.value = text;
        area.setAttribute('readonly', '');
        area.style.position = 'fixed';
        area.style.top = '-1000px';
        area.style.opacity = '0';
        document.body.appendChild(area);
        area.select();
        try { copied = document.execCommand('copy'); } catch (e) {}
        area.remove();
      }
      label.textContent = copied ? '已复制' : '复制失败';
      button.classList.toggle('copied', copied);
      clearTimeout(timer);
      timer = setTimeout(() => {
        label.textContent = defaultLabel;
        button.classList.remove('copied');
      }, 1600);
    });
  });

  // Scroll reveal.
  const revealEls = document.querySelectorAll('.reveal');
  const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (!('IntersectionObserver' in window) || reducedMotion) {
    revealEls.forEach((el) => el.classList.add('in'));
  } else {
    const io = new IntersectionObserver((entries, observer) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          entry.target.classList.add('in');
          observer.unobserve(entry.target);
        }
      });
    }, { rootMargin: '0px 0px -8% 0px', threshold: 0.12 });
    revealEls.forEach((el) => io.observe(el));
  }

  // Active section highlight in nav.
  const navLinks = Array.from(document.querySelectorAll('.nav-links a'));
  const targets = navLinks
    .map((link) => document.querySelector(link.getAttribute('href')))
    .filter(Boolean);
  if ('IntersectionObserver' in window && targets.length) {
    const visible = new Set();
    const navObserver = new IntersectionObserver((entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) visible.add(entry.target.id);
        else visible.delete(entry.target.id);
      });
      const active = targets.slice().reverse().find((target) => visible.has(target.id));
      navLinks.forEach((link) => {
        link.classList.toggle('active', !!active && link.getAttribute('href') === '#' + active.id);
      });
    }, { rootMargin: '-45% 0px -50% 0px', threshold: 0 });
    targets.forEach((section) => navObserver.observe(section));
  }
})();
