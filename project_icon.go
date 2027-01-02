package main

import (
	"bytes"
	"encoding/binary"
	"encoding/json"
	"image"
	_ "image/gif"
	_ "image/jpeg"
	_ "image/png"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"

	s "github.com/egoist/mygo/style"
	"github.com/egoist/mygo/ui"
)

// Project icon discovery mirrors OpenCode's project-icon finder: fixed app
// probes, a shallow bounded walk of asset directories, then ranked loading of
// PNG/JPEG/SVG/ICO/ICNS, appiconset, Windows icon folders and Icon Composer
// bundles. Icons are decoded lazily and cached per project root.

const (
	projectIconMaxBytes = 8 << 20
	projectIconMaxSVG   = 64 << 10
	projectIconMaxSide  = 4096
	projectIconMaxDepth = 4
	projectIconMaxDirs  = 400
	projectIconMaxEntry = 8000
	projectIconRecheck  = 120 * time.Second
)

type projectIconKind uint8

const (
	projectIconFile projectIconKind = iota
	projectIconICNS
	projectIconAppSet
	projectIconWindows
	projectIconComposer
)

type projectIconCandidate struct {
	rel     string
	kind    projectIconKind
	tier    int
	subtier int
	depth   int
	named   bool
}

type projectIconProbe struct {
	rel     string
	kind    projectIconKind
	subtier int
}

var projectIconProbes = []projectIconProbe{
	{"Assets.xcassets/AppIcon.appiconset", projectIconAppSet, 0},
	{"ios/App/Assets.xcassets/AppIcon.appiconset", projectIconAppSet, 0},
	{"build/icon.icns", projectIconICNS, 2},
	{"build/icon.svg", projectIconFile, 3},
	{"build/icon.png", projectIconFile, 4},
	{"src-tauri/icons/128x128@2x.png", projectIconFile, 4},
	{"resources/windows", projectIconWindows, 5},
}

var projectIconSkipDirs = map[string]bool{
	"node_modules": true, "target": true, "dist": true, "out": true, "build": true,
	"DerivedData": true, "Pods": true, "vendor": true, "third_party": true,
	"artifacts": true, "examples": true, "fixtures": true, "test": true, "tests": true,
	"coverage": true, "tmp": true, "research": true, "tools": true,
}

var projectIconAppDirs = map[string]bool{
	"src-tauri/icons": true, "resources": true, "icons": true,
	"extension/icons": true, "packaging": true,
}

var projectIconAssetParents = map[string]bool{
	"": true, "public": true, "static": true, "assets": true, "icons": true,
	"packaging": true, "resources": true, "art": true, "app": true,
	"site": true, "web": true, "website": true,
}

var icnsTagOrder = []string{"ic07", "ic13", "ic08", "ic12", "ic14", "ic09", "ic11", "ic10"}

type projectIconResult struct {
	Source  ui.ImageSource
	Path    string
	ModTime time.Time
}

func (a projectIconCandidate) compare(b projectIconCandidate) int {
	ag, bg := 0, 0
	if a.tier != 0 {
		ag = 1
	}
	if b.tier != 0 {
		bg = 1
	}
	if ag != bg {
		return ag - bg
	}
	if a.depth != b.depth {
		return a.depth - b.depth
	}
	if a.tier != b.tier {
		return a.tier - b.tier
	}
	if a.named != b.named {
		if a.named {
			return -1
		}
		return 1
	}
	if a.subtier != b.subtier {
		return a.subtier - b.subtier
	}
	return strings.Compare(a.rel, b.rel)
}

func projectIconNamed(rel, repoName string) bool {
	if len([]rune(repoName)) < 2 {
		return false
	}
	parts := strings.Split(rel, "/")
	if len(parts) > 3 {
		parts = parts[len(parts)-3:]
	}
	for _, part := range parts {
		if strings.Contains(part, repoName) {
			return true
		}
	}
	return false
}

func projectIconFileNameMatch(lower, repoName string) bool {
	if len([]rune(repoName)) < 2 {
		return false
	}
	switch filepath.Ext(lower) {
	case ".svg", ".png", ".jpg", ".jpeg", ".ico":
	default:
		return false
	}
	stem := strings.TrimSuffix(lower, filepath.Ext(lower))
	switch stem {
	case repoName, repoName + "-logo", repoName + "_logo", "logo-" + repoName, "logo_" + repoName,
		repoName + "-icon", repoName + "_icon", "icon-" + repoName, "icon_" + repoName:
		return true
	}
	return false
}

func classifyProjectIconFile(lower, relDir, parent, repoName string) (projectIconKind, int, int, bool) {
	if strings.HasSuffix(lower, ".icns") {
		return projectIconICNS, 0, 2, true
	}
	switch lower {
	case "app-icon.svg":
		return projectIconFile, 0, 3, true
	case "app-icon.png":
		return projectIconFile, 0, 4, true
	}
	if projectIconAppDirs[relDir] {
		switch lower {
		case "icon.svg":
			return projectIconFile, 0, 3, true
		case "icon.png":
			return projectIconFile, 0, 4, true
		}
	}
	switch lower {
	case "apple-touch-icon.png":
		return projectIconFile, 1, 0, true
	case "favicon.svg":
		return projectIconFile, 2, 0, true
	case "favicon.png":
		return projectIconFile, 3, 0, true
	case "favicon.ico":
		return projectIconFile, 3, 2, true
	}
	if projectIconAssetParents[parent] {
		switch lower {
		case "icon.svg":
			return projectIconFile, 2, 1, true
		case "icon.png":
			return projectIconFile, 3, 1, true
		case "logo.svg":
			return projectIconFile, 4, 0, true
		case "logo.png":
			return projectIconFile, 4, 1, true
		}
	}
	if projectIconFileNameMatch(lower, repoName) {
		return projectIconFile, 10, 0, true
	}
	return projectIconFile, 0, 0, false
}

type projectIconWalkDir struct {
	dir     string
	rel     string
	depth   int
	entries []os.DirEntry
}

func collectProjectIconCandidates(root, repoName string) []projectIconCandidate {
	rootEntries, err := os.ReadDir(root)
	if err != nil {
		return nil
	}
	byRel := make(map[string]projectIconCandidate)
	add := func(rel string, kind projectIconKind, tier, subtier int) {
		rel = strings.ReplaceAll(rel, "\\", "/")
		c := projectIconCandidate{
			rel: rel, kind: kind, tier: tier, subtier: subtier,
			depth: strings.Count(rel, "/") + 1,
			named: projectIconNamed(strings.ToLower(rel), repoName),
		}
		if old, ok := byRel[rel]; !ok || c.compare(old) < 0 {
			byRel[rel] = c
		}
	}
	for _, probe := range projectIconProbes {
		if _, err := os.Stat(filepath.Join(root, filepath.FromSlash(probe.rel))); err == nil {
			add(probe.rel, probe.kind, 0, probe.subtier)
		}
	}

	queue := []projectIconWalkDir{{dir: root, entries: rootEntries}}
	dirsVisited, entriesVisited := 0, 0
	for head := 0; head < len(queue); head++ {
		if dirsVisited >= projectIconMaxDirs || entriesVisited >= projectIconMaxEntry {
			break
		}
		dirsVisited++
		cur := queue[head]
		entries := cur.entries
		if entries == nil {
			entries, err = os.ReadDir(cur.dir)
			if err != nil {
				continue
			}
		}
		if cur.depth > 0 {
			nestedRepo := false
			for _, e := range entries {
				if e.Name() == ".git" {
					nestedRepo = true
					break
				}
			}
			if nestedRepo {
				continue
			}
		}
		relDir := strings.ToLower(cur.rel)
		parent := ""
		if relDir != "" {
			if i := strings.LastIndexByte(relDir, '/'); i >= 0 {
				parent = relDir[i+1:]
			} else {
				parent = relDir
			}
		}
		for _, entry := range entries {
			if entriesVisited >= projectIconMaxEntry {
				break
			}
			entriesVisited++
			name := entry.Name()
			if strings.HasPrefix(name, ".") {
				continue
			}
			rel := name
			if cur.rel != "" {
				rel = cur.rel + "/" + name
			}
			lower := strings.ToLower(name)
			typ := entry.Type()
			if typ.IsDir() {
				switch {
				case strings.HasSuffix(lower, ".appiconset"):
					add(rel, projectIconAppSet, 0, 0)
				case strings.HasSuffix(lower, ".icon"):
					add(rel, projectIconComposer, 0, 1)
				case cur.depth+1 < projectIconMaxDepth && !projectIconSkipDirs[name]:
					queue = append(queue, projectIconWalkDir{dir: filepath.Join(cur.dir, name), rel: rel, depth: cur.depth + 1})
				}
				continue
			}
			if typ != 0 && typ&os.ModeSymlink == 0 {
				continue
			}
			if kind, tier, subtier, ok := classifyProjectIconFile(lower, relDir, parent, repoName); ok {
				add(rel, kind, tier, subtier)
			}
		}
	}
	out := make([]projectIconCandidate, 0, len(byRel))
	for _, c := range byRel {
		out = append(out, c)
	}
	sort.Slice(out, func(i, j int) bool { return out[i].compare(out[j]) < 0 })
	return out
}

func resolveProjectIconPath(root, target string) (string, bool) {
	resolved, err := filepath.EvalSymlinks(target)
	if err != nil || resolved == root {
		return "", false
	}
	rel, err := filepath.Rel(root, resolved)
	if err != nil || rel == ".." || strings.HasPrefix(rel, ".."+string(filepath.Separator)) {
		return "", false
	}
	return resolved, true
}

func readProjectIconFile(path string, maxBytes int64) []byte {
	info, err := os.Stat(path)
	if err != nil || !info.Mode().IsRegular() || info.Size() <= 0 || info.Size() > maxBytes {
		return nil
	}
	data, err := os.ReadFile(path)
	if err != nil || len(data) == 0 || int64(len(data)) > maxBytes {
		return nil
	}
	return data
}

func pngDims(data []byte) (int, int) {
	if len(data) < 24 || !bytes.Equal(data[:8], []byte("\x89PNG\r\n\x1a\n")) || string(data[12:16]) != "IHDR" {
		return 0, 0
	}
	w := int(binary.BigEndian.Uint32(data[16:20]))
	h := int(binary.BigEndian.Uint32(data[20:24]))
	if w <= 0 || h <= 0 || w > projectIconMaxSide || h > projectIconMaxSide {
		return 0, 0
	}
	return w, h
}

func decodeProjectRaster(data []byte) ui.ImageSource {
	if len(data) == 0 || len(data) > projectIconMaxBytes {
		return nil
	}
	cfg, _, err := image.DecodeConfig(bytes.NewReader(data))
	if err != nil || cfg.Width <= 0 || cfg.Height <= 0 || cfg.Width > projectIconMaxSide || cfg.Height > projectIconMaxSide {
		return nil
	}
	bm, err := ui.DecodeBitmapScaled(data, 128)
	if err != nil {
		return nil
	}
	return bm
}

func decodeProjectICO(data []byte) ui.ImageSource {
	if len(data) < 6 || data[0] != 0 || data[1] != 0 || data[2] != 1 || data[3] != 0 {
		return nil
	}
	count := int(binary.LittleEndian.Uint16(data[4:6]))
	if count <= 0 || count > 256 {
		return nil
	}
	bestSide := -1
	var best []byte
	for i := 0; i < count; i++ {
		at := 6 + i*16
		if at+16 > len(data) {
			break
		}
		w, h := int(data[at]), int(data[at+1])
		if w == 0 {
			w = 256
		}
		if h == 0 {
			h = 256
		}
		size := int(binary.LittleEndian.Uint32(data[at+8 : at+12]))
		off := int(binary.LittleEndian.Uint32(data[at+12 : at+16]))
		if size <= 0 || off < 0 || off+size > len(data) {
			continue
		}
		payload := data[off : off+size]
		pw, ph := pngDims(payload)
		if pw == 0 || ph == 0 {
			continue
		}
		side := min(w, h)
		if best == nil || side > bestSide {
			best, bestSide = payload, side
		}
	}
	if best == nil {
		return nil
	}
	return decodeProjectRaster(best)
}

func decodeProjectICNS(data []byte) ui.ImageSource {
	if len(data) < 8 || string(data[:4]) != "icns" {
		return nil
	}
	declared := int(binary.BigEndian.Uint32(data[4:8]))
	if declared < 8 {
		return nil
	}
	end := min(len(data), declared)
	chunks := make(map[string][]byte)
	for at := 8; at+8 <= end; {
		tag := string(data[at : at+4])
		length := int(binary.BigEndian.Uint32(data[at+4 : at+8]))
		if length < 8 || at+length > end {
			break
		}
		payload := data[at+8 : at+length]
		if _, ok := chunks[tag]; !ok {
			if pw, ph := pngDims(payload); pw > 0 && ph > 0 {
				chunks[tag] = payload
			}
		}
		at += length
	}
	if len(chunks) == 0 {
		return nil
	}
	for _, tag := range icnsTagOrder {
		if payload := chunks[tag]; payload != nil {
			if src := decodeProjectRaster(payload); src != nil {
				return src
			}
		}
	}
	for _, payload := range chunks {
		if src := decodeProjectRaster(payload); src != nil {
			return src
		}
	}
	return nil
}

func loadProjectIconFile(path string) ui.ImageSource {
	ext := strings.ToLower(filepath.Ext(path))
	switch ext {
	case ".svg":
		data := readProjectIconFile(path, projectIconMaxSVG)
		if data == nil {
			return nil
		}
		svg, err := ui.ParseSVG(data)
		if err != nil || svg == nil {
			return nil
		}
		return svg
	case ".png", ".jpg", ".jpeg", ".gif":
		data := readProjectIconFile(path, projectIconMaxBytes)
		if data == nil {
			return nil
		}
		return decodeProjectRaster(data)
	case ".ico":
		data := readProjectIconFile(path, projectIconMaxBytes)
		if data == nil {
			return nil
		}
		return decodeProjectICO(data)
	}
	return nil
}

func fileModTime(path string) time.Time {
	if info, err := os.Stat(path); err == nil {
		return info.ModTime()
	}
	return time.Time{}
}

func loadProjectAppIconSet(root, dir string) *projectIconResult {
	entries, err := os.ReadDir(dir)
	if err != nil {
		return nil
	}
	var bestPath string
	bestSide := 0
	for i, entry := range entries {
		if i >= 128 {
			break
		}
		if entry.IsDir() {
			continue
		}
		ext := strings.ToLower(filepath.Ext(entry.Name()))
		if ext != ".png" && ext != ".jpg" && ext != ".jpeg" {
			continue
		}
		path, ok := resolveProjectIconPath(root, filepath.Join(dir, entry.Name()))
		if !ok {
			continue
		}
		data := readProjectIconFile(path, projectIconMaxBytes)
		if data == nil {
			continue
		}
		cfg, _, err := image.DecodeConfig(bytes.NewReader(data))
		if err != nil || cfg.Width <= 0 || cfg.Height <= 0 || cfg.Width > projectIconMaxSide || cfg.Height > projectIconMaxSide {
			continue
		}
		side := min(cfg.Width, cfg.Height)
		better := bestPath == "" || (side >= 256 && bestSide >= 256 && side < bestSide) || (bestSide < 256 && side > bestSide)
		if better {
			bestPath, bestSide = path, side
		}
	}
	if bestPath == "" {
		return nil
	}
	src := loadProjectIconFile(bestPath)
	if src == nil {
		return nil
	}
	return &projectIconResult{Source: src, Path: bestPath, ModTime: fileModTime(bestPath)}
}

func loadProjectWindowsIcons(root, dir string) *projectIconResult {
	entries, err := os.ReadDir(dir)
	if err != nil {
		return nil
	}
	type winIcon struct {
		name string
		dist int
	}
	var icons []winIcon
	for _, entry := range entries {
		if entry.IsDir() {
			continue
		}
		name := strings.ToLower(entry.Name())
		if !strings.HasPrefix(name, "icon-") || !strings.HasSuffix(name, ".png") {
			continue
		}
		n, err := strconv.Atoi(strings.TrimSuffix(strings.TrimPrefix(name, "icon-"), ".png"))
		if err != nil {
			continue
		}
		icons = append(icons, winIcon{name: entry.Name(), dist: absInt(n - 128)})
	}
	sort.Slice(icons, func(i, j int) bool {
		if icons[i].dist != icons[j].dist {
			return icons[i].dist < icons[j].dist
		}
		return icons[i].name < icons[j].name
	})
	if len(icons) > 128 {
		icons = icons[:128]
	}
	for _, item := range icons {
		path, ok := resolveProjectIconPath(root, filepath.Join(dir, item.name))
		if !ok {
			continue
		}
		src := loadProjectIconFile(path)
		if src == nil {
			continue
		}
		return &projectIconResult{Source: src, Path: path, ModTime: fileModTime(path)}
	}
	return nil
}

type composerManifest struct {
	Groups []struct {
		Hidden *bool `json:"hidden"`
		Layers []struct {
			ImageName      string `json:"image-name"`
			ImageNameSpecs []struct {
				Value string `json:"value"`
			} `json:"image-name-specializations"`
			Hidden *bool `json:"hidden"`
		} `json:"layers"`
	} `json:"groups"`
}

func pickComposerLayerName(name string, specs []struct {
	Value string `json:"value"`
}) string {
	if name != "" {
		return name
	}
	for _, spec := range specs {
		if spec.Value != "" {
			return spec.Value
		}
	}
	return ""
}

func loadProjectComposer(root, dir string) *projectIconResult {
	manifestPath, ok := resolveProjectIconPath(root, filepath.Join(dir, "icon.json"))
	if !ok {
		return nil
	}
	data := readProjectIconFile(manifestPath, 64<<10)
	if data == nil {
		return nil
	}
	var manifest composerManifest
	if err := json.Unmarshal(data, &manifest); err != nil {
		return nil
	}
	layers := 0
	for _, group := range manifest.Groups {
		if group.Hidden != nil && *group.Hidden {
			continue
		}
		for _, layer := range group.Layers {
			if layer.Hidden != nil && *layer.Hidden {
				continue
			}
			name := pickComposerLayerName(layer.ImageName, layer.ImageNameSpecs)
			if name == "" {
				continue
			}
			layers++
			if layers > 32 {
				return nil
			}
			if strings.ContainsRune(name, 0) {
				continue
			}
			ext := strings.ToLower(filepath.Ext(name))
			if ext != ".svg" && ext != ".png" && ext != ".jpg" && ext != ".jpeg" {
				continue
			}
			asset, ok := resolveProjectIconPath(root, filepath.Join(dir, "Assets", filepath.FromSlash(name)))
			if !ok {
				continue
			}
			src := loadProjectIconFile(asset)
			if src == nil {
				continue
			}
			return &projectIconResult{Source: src, Path: asset, ModTime: fileModTime(asset)}
		}
	}
	return nil
}

func discoverProjectIcon(root string) *projectIconResult {
	realRoot, err := filepath.EvalSymlinks(root)
	if err != nil {
		return nil
	}
	repoName := strings.ToLower(filepath.Base(realRoot))
	candidates := collectProjectIconCandidates(realRoot, repoName)
	for _, cand := range candidates {
		target, ok := resolveProjectIconPath(realRoot, filepath.Join(realRoot, filepath.FromSlash(cand.rel)))
		if !ok {
			continue
		}
		var result *projectIconResult
		switch cand.kind {
		case projectIconComposer:
			result = loadProjectComposer(realRoot, target)
		case projectIconAppSet:
			result = loadProjectAppIconSet(realRoot, target)
		case projectIconWindows:
			result = loadProjectWindowsIcons(realRoot, target)
		case projectIconICNS:
			if data := readProjectIconFile(target, projectIconMaxBytes); data != nil {
				if src := decodeProjectICNS(data); src != nil {
					result = &projectIconResult{Source: src, Path: target, ModTime: fileModTime(target)}
				}
			}
		default:
			if src := loadProjectIconFile(target); src != nil {
				result = &projectIconResult{Source: src, Path: target, ModTime: fileModTime(target)}
			}
		}
		if result != nil && result.Source != nil {
			return result
		}
	}
	return nil
}

func projectInitial(name string) string {
	for _, r := range name {
		if (r >= 'a' && r <= 'z') || (r >= 'A' && r <= 'Z') || (r >= '0' && r <= '9') {
			return strings.ToUpper(string(r))
		}
		if r > 127 {
			return strings.ToUpper(string(r))
		}
	}
	return "•"
}

func projectTileTone(p uiPalette, key string) (fg, bg, border s.Color) {
	var hash uint32 = 2166136261
	for _, b := range []byte(strings.ToLower(key)) {
		hash ^= uint32(b)
		hash *= 16777619
	}
	tones := [5]struct{ fg, bg, border s.Color }{
		{p.cyan, p.cyanSoft, p.cyan.Alpha(0.30)},
		{p.green, p.greenSoft, p.green.Alpha(0.30)},
		{p.amber, p.amberSoft, p.amber.Alpha(0.34)},
		{p.accent, p.accentSoft, p.accentBorder},
		{p.accent2, p.accent2.Alpha(0.14), p.accent2.Alpha(0.34)},
	}
	t := tones[hash%uint32(len(tones))]
	return t.fg, t.bg, t.border
}

func absInt(v int) int {
	if v < 0 {
		return -v
	}
	return v
}

type projectIconEntry struct {
	sig       *ui.Signal[ui.ImageSource]
	path      string
	modTime   time.Time
	loading   bool
	checkedAt time.Time
	checked   bool
}

type projectIconStore struct {
	mu      sync.Mutex
	entries map[string]*projectIconEntry
}

func newProjectIconStore() *projectIconStore {
	return &projectIconStore{entries: make(map[string]*projectIconEntry)}
}

func (s *projectIconStore) request(root string) (*ui.Signal[ui.ImageSource], bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	entry := s.entries[root]
	if entry == nil {
		entry = &projectIconEntry{sig: ui.NewSignal[ui.ImageSource](nil)}
		s.entries[root] = entry
	}
	if entry.loading || (entry.checked && time.Since(entry.checkedAt) < projectIconRecheck) {
		return entry.sig, false
	}
	entry.loading = true
	return entry.sig, true
}

func (s *projectIconStore) complete(root string, sig *ui.Signal[ui.ImageSource], result *projectIconResult) {
	s.mu.Lock()
	entry := s.entries[root]
	if entry == nil || entry.sig != sig {
		s.mu.Unlock()
		return
	}
	entry.loading = false
	entry.checked = true
	entry.checkedAt = time.Now()
	changed := false
	if result == nil {
		if entry.path != "" {
			entry.path = ""
			entry.modTime = time.Time{}
			changed = true
		}
	} else if entry.path != result.Path || !entry.modTime.Equal(result.ModTime) {
		entry.path = result.Path
		entry.modTime = result.ModTime
		changed = true
	}
	first := entry.sig.Peek() == nil && result != nil
	s.mu.Unlock()
	if changed || first {
		var src ui.ImageSource
		if result != nil {
			src = result.Source
		}
		sig.Set(src)
	}
}

func (a *qcinApp) projectIconSignal(ctx *ui.Context, root string) *ui.Signal[ui.ImageSource] {
	sig, start := a.projectIcons.request(root)
	if start {
		go func(root string, sig *ui.Signal[ui.ImageSource], ctx *ui.Context) {
			result := discoverProjectIcon(root)
			post := func() { a.projectIcons.complete(root, sig, result) }
			if ctx != nil {
				ctx.Post(post)
			} else {
				post()
			}
		}(root, sig, ctx)
	}
	return sig
}
