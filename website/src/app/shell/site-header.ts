import { ChangeDetectionStrategy, Component, computed, inject, signal } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { NavigationEnd, Router, RouterLink, RouterLinkActive } from '@angular/router';
import { filter } from 'rxjs';

import { Lang, downloadPath, french, homePath } from '../core/lang';
import { Language } from '../core/language';
import { NAME, REPOSITORY } from '../core/site';
import { ThemeStore } from '../core/theme.store';
import { docPath } from '../docs/doc-index';
import { Logo } from './logo';

const FR = {
  home: `${NAME}, accueil`,
  main: 'Principale',
  day: 'Une journée',
  docs: 'Documentation',
  download: 'Télécharger',
  toLight: 'Passer au thème clair',
  toDark: 'Passer au thème sombre',
  menu: 'Menu',
  source: 'Le code source sur GitHub',
  switchTo: 'EN: read this page in English',
};

const EN: typeof FR = {
  home: `${NAME}, home`,
  main: 'Main',
  day: 'A day',
  docs: 'Documentation',
  download: 'Download',
  toLight: 'Switch to the light theme',
  toDark: 'Switch to the dark theme',
  menu: 'Menu',
  source: 'Source code on GitHub',
  switchTo: french('FR : lire cette page en français'),
};

const TEXT: Readonly<Record<Lang, typeof FR>> = { fr: french(FR), en: EN };

@Component({
  selector: 'app-site-header',
  imports: [RouterLink, RouterLinkActive, Logo],
  templateUrl: './site-header.html',
  styleUrl: './site-header.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SiteHeader {
  protected readonly theme = inject(ThemeStore);
  protected readonly language = inject(Language);
  protected readonly name = NAME;
  protected readonly repository = REPOSITORY;
  protected readonly menuOpen = signal(false);

  protected readonly t = computed(() => TEXT[this.language.lang()]);
  protected readonly links = computed(() => {
    const lang = this.language.lang();
    return { home: homePath(lang), docs: docPath('overview', lang), download: downloadPath(lang) };
  });

  /** Where the switch lands in the other language: the section its page says is being read. */
  protected readonly section = computed(() => this.language.section() ?? undefined);

  constructor() {
    inject(Router)
      .events.pipe(
        filter((event) => event instanceof NavigationEnd),
        takeUntilDestroyed(),
      )
      .subscribe(() => this.menuOpen.set(false));
  }

  protected toggleMenu(): void {
    this.menuOpen.update((open) => !open);
  }
}
