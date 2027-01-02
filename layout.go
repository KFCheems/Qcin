package main

// defaultDensity is the neutral compactness value (50 maps to scale 1.0).
// Lower values tighten spacing across the sidebar, launcher and workspace
// chrome; higher values open the layout up.
const defaultDensity = 50.0

func clampDensity(v float32) float32 {
	if v <= 0 {
		return float32(defaultDensity)
	}
	if v < 1 {
		return 1
	}
	if v > 100 {
		return 100
	}
	return v
}

func densityFactor(v float64) float32 {
	if v <= 0 {
		v = defaultDensity
	}
	if v < 1 {
		v = 1
	}
	if v > 100 {
		v = 100
	}
	return 0.8 + 0.004*float32(v)
}

func densityLabel(v float64) string {
	switch {
	case v <= 30:
		return "紧凑"
	case v >= 70:
		return "宽松"
	default:
		return "标准"
	}
}

// scaled returns base spacing scaled by the current user density. Call it
// inside reactive style bindings so changes repaint immediately.
func (a *qcinApp) scaled(base float32) float32 {
	return base * densityFactor(a.density.Get())
}

// scaledF returns a reactive spacing value for style attributes such as
// s.PaddingX, s.PaddingY, s.Gap and s.Height.
func (a *qcinApp) scaledF(base float32) func() float32 {
	return func() float32 { return base * densityFactor(a.density.Get()) }
}
