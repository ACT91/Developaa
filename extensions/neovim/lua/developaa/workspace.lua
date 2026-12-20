local util = require("developaa.util")

local M = {}

M.MARKERS = {
  ".git",
  "package.json",
  "Cargo.toml",
  "pyproject.toml",
  "go.mod",
  "pom.xml",
  "build.gradle",
  "build.gradle.kts",
  "composer.json",
  "Gemfile",
}

local function join(root, name)
  local separator = util.is_windows and "\\" or "/"
  if root:sub(-1) == "/" or root:sub(-1) == "\\" then
    return root .. name
  end
  return root .. separator .. name
end

M.join = join

--- Lightweight manifest inspection. Only metadata and dependency names are
--- read; source files are never opened by the connector for analysis.
function M.detect_metadata(root)
  if util.file_exists(join(root, "package.json")) then
    local handle = io.open(join(root, "package.json"), "r")
    if handle then
      local ok, raw = pcall(handle.read, handle, "*a")
      handle:close()
      if ok and type(raw) == "string" then
        raw = raw:gsub("^\239\187\191", "")
        local decoded_ok, manifest = pcall(vim.json.decode, raw)
        if decoded_ok and type(manifest) == "table" then
          local dependencies = {}
          if type(manifest.dependencies) == "table" then
            for key, value in pairs(manifest.dependencies) do
              dependencies[key] = value
            end
          end
          if type(manifest.devDependencies) == "table" then
            for key, value in pairs(manifest.devDependencies) do
              dependencies[key] = value
            end
          end
          local function has(name)
            return dependencies[name] ~= nil
          end
          local framework
          if has("next") then
            framework = "Next.js"
          elseif has("nuxt") then
            framework = "Nuxt"
          elseif has("svelte") then
            framework = "Svelte"
          elseif has("vue") then
            framework = "Vue"
          elseif has("@angular/core") then
            framework = "Angular"
          elseif has("astro") then
            framework = "Astro"
          elseif has("react-native") then
            framework = "React Native"
          elseif has("electron") then
            framework = "Electron"
          elseif has("react") then
            framework = "React"
          end
          local typescript = has("typescript") or util.file_exists(join(root, "tsconfig.json"))
          return {
            language = typescript and "TypeScript" or "JavaScript",
            framework = framework,
          }
        end
        return { language = "JavaScript" }
      end
    end
  end

  if util.file_exists(join(root, "Cargo.toml")) then
    return { language = "Rust" }
  end
  if
    util.file_exists(join(root, "pyproject.toml"))
    or util.file_exists(join(root, "requirements.txt"))
    or util.file_exists(join(root, "Pipfile"))
  then
    return { language = "Python" }
  end
  if util.file_exists(join(root, "go.mod")) then
    return { language = "Go" }
  end
  if util.file_exists(join(root, "pom.xml")) then
    return { language = "Java", framework = "Maven" }
  end
  if util.file_exists(join(root, "build.gradle")) or util.file_exists(join(root, "build.gradle.kts")) then
    return {
      language = util.file_exists(join(root, "build.gradle.kts")) and "Kotlin" or "Java",
      framework = "Gradle",
    }
  end
  if util.file_exists(join(root, "composer.json")) then
    return { language = "PHP" }
  end
  if util.file_exists(join(root, "Gemfile")) then
    return { language = "Ruby" }
  end

  return {}
end

function M.resolve_root(bufnr, configured)
  local root
  if type(configured) == "string" and #util.trim(configured) > 0 then
    root = vim.fn.fnamemodify(vim.fn.expand(util.trim(configured)), ":p")
  else
    local source = bufnr or 0
    local ok, found = pcall(vim.fs.root, source, M.MARKERS)
    if not ok or not found then
      local cwd = vim.fn.getcwd()
      local cwd_ok, cwd_found = pcall(vim.fs.root, cwd, M.MARKERS)
      found = cwd_ok and cwd_found or cwd
    end
    root = vim.fn.fnamemodify(found, ":p")
  end
  return util.display_path(root)
end

function M.context(bufnr, configured_root)
  local root = M.resolve_root(bufnr, configured_root)
  local metadata = M.detect_metadata(root)
  local name = vim.fn.fnamemodify(root, ":t")
  if type(name) ~= "string" or #name == 0 then
    name = root
  end
  return {
    id = util.workspace_id_for(root),
    root = root,
    name = name,
    language = metadata.language,
    framework = metadata.framework,
  }
end

return M
