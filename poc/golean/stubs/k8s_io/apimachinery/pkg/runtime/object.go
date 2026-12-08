// STUB (poc/golean): replaces k8s.io/apimachinery/pkg/runtime, whose real closure
// (cbor, structured-merge-diff, encoding/json/jsontext) is outside golean's reach.
// Only the declaration the authorizer packages use is kept, copied verbatim from
// runtime/interfaces.go.
package runtime

import "k8s_io/apimachinery/pkg/runtime/schema"

type Object interface {
	GetObjectKind() schema.ObjectKind
	DeepCopyObject() Object
}
