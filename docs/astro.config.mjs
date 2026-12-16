// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

export default defineConfig({
  site: 'https://rain6435.github.io',
  base: '/Rust-SQL',
  integrations: [
    starlight({
      title: 'Rust-SQL',
      description:
        'Fast, lightweight, cross-database SQL client written in Rust — Desktop GUI, Terminal UI, Multi-user Web UI & Headless CLI.',
      logo: {
        src: './src/assets/logo.png',
        alt: 'Rust-SQL',
      },
      favicon: '/favicon.png',
      social: [
        {
          icon: 'github',
          label: 'GitHub',
          href: 'https://github.com/Rain6435/Rust-SQL',
        },
      ],
      editLink: {
        baseUrl: 'https://github.com/Rain6435/Rust-SQL/edit/main/docs/',
      },
      customCss: ['./src/styles/custom.css'],
      sidebar: [
        {
          label: 'Getting Started',
          items: [
            { label: 'Installation', slug: 'getting-started/installation' },
            { label: 'Quick Start', slug: 'getting-started/quick-start' },
            { label: 'Supported Databases', slug: 'getting-started/databases' },
          ],
        },
        {
          label: 'Interfaces',
          items: [
            { label: 'Desktop GUI', slug: 'interfaces/desktop-gui' },
            { label: 'Terminal UI (TUI)', slug: 'interfaces/terminal-ui' },
            { label: 'Multi-user Web UI', slug: 'interfaces/web-ui' },
            { label: 'Headless CLI & Batch', slug: 'interfaces/cli-batch' },
          ],
        },
        {
          label: 'User Guides',
          items: [
            { label: 'Connecting & Profiles', slug: 'guides/connecting-and-profiles' },
            { label: 'Querying & Parameters', slug: 'guides/querying-and-parameters' },
            { label: 'Data Grid, Import & Export', slug: 'guides/data-grid-and-import-export' },
            { label: 'Visual Schema, ERD & EXPLAIN', slug: 'guides/visual-schema-and-explain' },
            { label: 'Transactions & DBA Tools', slug: 'guides/transactions-and-dba' },
            { label: 'AI SQL Assistant', slug: 'guides/ai-assistant' },
          ],
        },
        {
          label: 'Security & Networking',
          items: [
            { label: 'AST Safety & Read-Only Mode', slug: 'security/safety-and-readonly' },
            { label: 'Encryption & Keychain', slug: 'security/encryption-and-keychain' },
            { label: 'TLS & SSH Tunnels', slug: 'security/tls-and-ssh-tunnels' },
            { label: 'Single Sign-On', slug: 'security/single-sign-on' },
            { label: 'Threat Model', slug: 'security/threat-model' },
          ],
        },
        {
          label: 'Reference',
          items: [
            { label: 'CLI Flags & Environment', slug: 'reference/cli-flags' },
            { label: 'Configuration File', slug: 'reference/configuration' },
            { label: 'Keyboard Shortcuts', slug: 'reference/keyboard-shortcuts' },
            { label: 'Web IPC & HTTP API', slug: 'reference/web-ipc-api' },
            { label: 'Logging', slug: 'reference/logging' },
          ],
        },
        {
          label: 'Architecture & Development',
          items: [
            { label: 'Architecture', slug: 'development/architecture' },
            { label: 'Building & Testing', slug: 'development/building-and-testing' },
            { label: 'Contributing & Releases', slug: 'development/contributing-and-release' },
          ],
        },
      ],
    }),
  ],
});
