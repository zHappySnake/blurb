# Making extensions

A custom extension adds its own `{{Variables}}` to Blurb. It's a folder with two files: `extension.json` says what it is, and `main.lua` gets the values. It's written in [Lua](https://www.lua.org/manual/5.4/) and needs nothing else installed.

## Get started

1. In Blurb, click **Settings → Live info → Create extension**. This adds a small working extension and opens its folder.
2. Change the two files.
3. Click **Reload extensions**, and switch your extension on.

If there's a mistake, the extension's page under **Settings → Live info** says what and in which line. To share an extension, zip its folder. To install one, unzip it into the extensions folder:

| System | Folder |
|---|---|
| Windows | `%APPDATA%\blurb\extensions` |
| Linux | `~/.config/blurb/extensions` |
| macOS | `~/Library/Application Support/blurb/extensions` |

**Open folder** on the same page opens it. If you used the app when it was called vrcosc, the folder is in `vrcosc` instead of `blurb`.

There are two [examples](../examples/extensions): [dice](../examples/extensions/dice) and [github-stars](../examples/extensions/github-stars), which uses the web.

## extension.json

```json
{
  "name": "GitHub stars",
  "about": "How many stars a GitHub project has",
  "author": "You",
  "version": "1.0",
  "hosts": ["api.github.com"],
  "every": 300,
  "variables": [
    { "name": "GitHubStars", "label": "Stars", "description": "Number of stars (1234)" }
  ],
  "settings": [
    { "key": "project", "label": "Project", "hint": "owner/name", "default": "" }
  ]
}
```

| Field | What it's for |
|---|---|
| `name` | Shown in the app |
| `variables` | What it adds. `name` is what goes between `{{` and `}}`: letters and digits only, and not used by anything else. `label` and `description` are shown in the **Insert** list |
| `about`, `author`, `version` | Optional, shown on the extension's page |
| `hosts` | The websites it may connect to, without `https://`. Each one has to be listed in full, so `example.com` doesn't include `api.example.com`. People see this list before turning it on |
| `every` | Seconds between updates, from 1. The default is 5 |
| `settings` | Text fields. With at least one, the extension's page has them while it's on. `key` is its name in `main.lua`, `label` is shown next to it, `hint` is shown while it's empty, and `default` is what it starts with. `"secret": true` hides what's typed |

Only `name` and `variables` are required.

## main.lua

Blurb calls `update()` every few seconds. Return a value for each variable:

```lua
function update()
  local body, err = http.get("https://api.github.com/repos/" .. settings.project)
  if not body then
    log("GitHub: " .. err)
    return
  end
  return { GitHubStars = json.decode(body).stargazers_count }
end
```

- Values are text or numbers. A variable you leave out has no data, so text in `[[ ]]` around it is hidden.
- Returning nothing keeps the last values. That's handy when a website doesn't answer.
- An error clears the values, and the extension's page shows it. `update()` is called again at the next turn.
- Variables outside of `update()` keep their value until the extension is turned off or reloaded.
- When someone changes a setting, `update()` runs again right away.

| Function | Does |
|---|---|
| `settings.key` | What was entered for that setting, always as text |
| `http.get(url, headers)` | Returns the answer as text, or `nil` and the reason. `headers` is optional: `{ Authorization = "..." }` |
| `http.post(url, body, headers)` | The same, sending `body`. Doesn't follow redirects |
| `json.decode(text)` | Turns JSON into a table, or returns `nil` and the reason |
| `json.encode(table)` | Turns a table into JSON |
| `log(...)` or `print(...)` | Adds a line to the extension's **Log** |

Lua's own `string`, `table`, `math` and `utf8` are there, and `os.time`, `os.date` and `os.clock`.

## Limits

An extension can't open files, start programs or see your messages, and can only reach the websites in `hosts`. It gets about a second of computing, 10 web requests and 32 MB of memory for each update. A web request may take 10 seconds and return 1 MB.

What's typed into settings, including secret ones, is saved as plain text in Blurb's `project.json`. An extension can send its own settings to the websites it lists, so only enter a password or key if you trust it.
