// STUB (poc/golean): replaces k8s.io/klog/v2 (logging; no effect on authorization
// results). Only the call shapes used by the staged apimachinery packages exist,
// and they do nothing.
package klog

type Verbose bool

func V(level int) Verbose                                           { return false }
func (v Verbose) InfoS(msg string, keysAndValues ...interface{})    {}
func ErrorS(err error, msg string, keysAndValues ...interface{})    {}
