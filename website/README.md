# Starko website

This directory is a standalone MarkoPress project. Run these commands here with Node.js 24; the website does not require Cargo or NSH.

```sh
npm ci
npm run dev
```

`pages/index.marko` is the landing page. Its browser counter is a Marko illustration, not an embedded NSH runtime. Add documentation under `content/` with `title`, `description`, and numeric `order` in the frontmatter.

## GitHub Pages

Build and preview the project-site path locally:

```sh
PAGES_BASE=/starko/ npm run build
PAGES_BASE=/starko/ npm run preview
```

Open `/starko/` on the preview server. Check the counter, Reset, the three documentation links and the Starko link back home. The upload directory is `dist/server/public/` (the hosting service supplies the prefix).

In the GitHub repository, select **Settings → Pages → Build and deployment → Source → GitHub Actions**. The Pages workflow builds pull requests without deploying them. Changes to this directory or the workflow on `main` deploy to `https://<owner>.github.io/<repository>/`. You can also run **Starko website** manually on `main`. For a custom domain served at the root, change `PAGES_BASE` in the workflow to `/`.
