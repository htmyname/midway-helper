# Code signing policy

Windows releases of Midway Helper are set up to be signed through
[SignPath Foundation](https://signpath.org)'s free code signing for open source projects.
The application is pending; until it is approved, releases are published unsigned and say
so on their release page.

Once approved: Free code signing provided by [SignPath.io](https://about.signpath.io),
certificate by [SignPath Foundation](https://signpath.org).

## What gets signed

Only the program, `midway-helper.exe`, and its installer, `MidwayHelper-Setup-vX.Y.Z.exe`,
which holds it, built from this repository's source by the
[release workflow](.github/workflows/release.yml) on GitHub-hosted runners, from a version
tag. Nothing built elsewhere is signed, and every signing request is approved by hand.
Each release also carries a GitHub build provenance attestation.

## Team roles

- Committers and reviewers: [the repository owner](https://github.com/htmyname). Changes
  from anyone else arrive as pull requests and are reviewed before they are merged.
- Approvers: [the repository owner](https://github.com/htmyname).

Every member uses multi-factor authentication on GitHub and on SignPath.

## Privacy policy

This program will not transfer any information to other networked systems unless
specifically requested by the user or the person installing or operating it, with one
exception that the user controls: checking for new versions.

**Checking for new versions.** With **Notify me of new versions** on, which is the default,
the program asks GitHub for the latest release of this project when it opens and every
12 hours while it runs; **Check now** asks once. The request is an HTTPS GET to
`api.github.com` that only reads the public release information. It sends no data about the
user or their games; like any web request, it reaches GitHub with the user's IP address and
the program's name and version, under
[GitHub's privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).
The connection screen says that the program checks GitHub and where to turn it off, and
turning off **Notify me of new versions** in the gear menu stops the checks.

**Updating.** Only when the user chooses **Update**, the program downloads the new
version's installer from this project's releases on `github.com`, checks it against the
SHA-256 that GitHub publishes for it, and runs it. Nothing is downloaded otherwise.

It opens a local-only connection (127.0.0.1) to receive Dota 2's Game State Integration
data from Dota on the same PC, keeps the hero from it in memory, and writes its settings
to `%APPDATA%\midway-helper`. It changes nothing outside that folder except the Game State
Integration file it creates in Dota's configuration folder when you choose
**Install GSI configuration**. The installer writes to the user's own programs folder and
Start menu; uninstalling removes the program and that Game State Integration file, and
keeps the settings.

## Setting up SignPath (maintainers)

1. Apply at [signpath.org](https://signpath.org) ("Apply for Free Code Signing") with the
   repository, the releases page and a short description.
2. Once approved, in SignPath: add the predefined Trusted Build System **GitHub.com** and
   link it to the project; name the project **Midway Helper** (the product name in the
   executable); add two artifact configurations, `app` and `installer`, from
   [`.signpath/app.xml`](.signpath/app.xml) and
   [`.signpath/installer.xml`](.signpath/installer.xml); and create a release signing policy that requires manual
   approval.
3. Create a CI user with submitter rights on that policy and an API token for it.
4. In GitHub, under Settings > Secrets and variables > Actions, add the secret
   `SIGNPATH_API_TOKEN` and the variables `SIGNPATH_ORGANIZATION_ID`,
   `SIGNPATH_PROJECT_SLUG` and `SIGNPATH_SIGNING_POLICY_SLUG`. The release workflow signs
   from then on; until the organization variable exists it skips signing.
5. Replace the "pending" paragraph at the top of this file with the sentence that follows
   it.
