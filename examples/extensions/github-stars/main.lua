function update()
  local body, err = http.get("https://api.github.com/repos/" .. settings.project)
  if not body then
    log("GitHub: " .. err)
    return -- Nothing returned, so the last number stays.
  end
  return { GitHubStars = json.decode(body).stargazers_count }
end
