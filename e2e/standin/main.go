// Command standin is a STAND-IN webhook used only to self-test the kind end-to-end harness.
// It is NOT a Cedar implementation: it answers SubjectAccessReview and
// AuthorizationConditionsReview from a static per-user rule table (the file named by
// STANDIN_RULES_FILE) and evaluates a tiny condition language, so that the harness can be shown to
// drive both phases of conditional authorization (authorization, then admission) end to end.
//
// Contract implemented (the same one the real webhook must provide):
//   - POST /authorize         SubjectAccessReview (authorization.k8s.io/v1), answered with status
//   - POST /conditionsreview  AuthorizationConditionsReview (authorization.k8s.io/v1alpha1), answered with response
//     (both paths accept either kind, discriminated by TypeMeta)
//   - GET /healthz, GET /readyz
//   - GET /debug/counters     optional, used by the harness for "acr_reviews" expectations
//
// Condition language (condition.type = "standin.example.com/v1"), evaluated on the admission request:
//
//	true | false | error
//	name-prefix:<p>   object.metadata.name (or the request name on DELETE) starts with p
//	label:<k>=<v>     object label equals v; old-label:<k>=<v> reads oldObject
//	data:<k>=<v>      object data[k] equals v; old-data:<k>=<v> reads oldObject
//	operation:<OP>    the admission operation equals OP
//
// Anything else (including "error") evaluates to an error.
package main

import (
	"crypto/tls"
	"encoding/json"
	"fmt"
	"log"
	"net/http"
	"os"
	"strings"
	"sync"
)

type rule struct {
	User string `json:"user"`
	// Verbs the rule applies to at authorization time; empty means all verbs. Only configmaps and
	// leases are decided, every other resource gets NoOpinion.
	Verbs []string `json:"verbs,omitempty"`
	// Decision is the authorization-time decision in the v1 wire format (type plus payload).
	Decision map[string]any `json:"decision"`
	// Behavior "http500" makes the SubjectAccessReview call fail. ACRBehavior "http500" makes the
	// AuthorizationConditionsReview call fail, and "malformed" answers it without a response.
	Behavior    string `json:"behavior,omitempty"`
	ACRBehavior string `json:"acrBehavior,omitempty"`
}

type server struct {
	rules []rule
	mu    sync.Mutex
	sars  int
	acrs  map[string]int
}

func main() {
	var cfg struct {
		Rules []rule `json:"rules"`
	}
	if f := os.Getenv("STANDIN_RULES_FILE"); f != "" {
		b, err := os.ReadFile(f)
		if err != nil {
			log.Fatal(err)
		}
		if err := json.Unmarshal(b, &cfg); err != nil {
			log.Fatal(err)
		}
	}
	s := &server{rules: cfg.Rules, acrs: map[string]int{}}
	mux := http.NewServeMux()
	mux.HandleFunc("/authorize", s.review)
	mux.HandleFunc("/conditionsreview", s.review)
	mux.HandleFunc("/healthz", func(w http.ResponseWriter, _ *http.Request) { fmt.Fprint(w, "ok") })
	mux.HandleFunc("/readyz", func(w http.ResponseWriter, _ *http.Request) { fmt.Fprint(w, "ok") })
	mux.HandleFunc("/debug/counters", s.counters)
	addr := getenv("LISTEN_ADDR", "127.0.0.1:8443")
	srv := &http.Server{Addr: addr, Handler: mux, TLSConfig: &tls.Config{MinVersion: tls.VersionTLS12}}
	log.Printf("standin (harness self-test only) listening on %s with %d rules", addr, len(s.rules))
	log.Fatal(srv.ListenAndServeTLS(getenv("TLS_CERT_PATH", "/kca/certs/server.crt"), getenv("TLS_KEY_PATH", "/kca/certs/server.key")))
}

func getenv(k, d string) string {
	if v := os.Getenv(k); v != "" {
		return v
	}
	return d
}

func (s *server) counters(w http.ResponseWriter, _ *http.Request) {
	s.mu.Lock()
	defer s.mu.Unlock()
	reply(w, map[string]any{"subjectAccessReviews": s.sars, "conditionsReviewsByUser": s.acrs})
}

func (s *server) review(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "POST only", http.StatusMethodNotAllowed)
		return
	}
	var in map[string]any
	if err := json.NewDecoder(r.Body).Decode(&in); err != nil {
		http.Error(w, err.Error(), http.StatusBadRequest)
		return
	}
	switch in["kind"] {
	case "SubjectAccessReview":
		s.sar(w, in)
	case "AuthorizationConditionsReview":
		s.acr(w, in)
	default:
		http.Error(w, fmt.Sprintf("unsupported kind %v", in["kind"]), http.StatusBadRequest)
	}
}

// path walks nested maps; a missing part yields nil.
func path(m any, keys ...string) any {
	for _, k := range keys {
		mm, ok := m.(map[string]any)
		if !ok {
			return nil
		}
		m = mm[k]
	}
	return m
}

func str(v any) string { s, _ := v.(string); return s }

func (s *server) find(user, verb string) *rule {
	for i := range s.rules {
		r := &s.rules[i]
		if r.User != user {
			continue
		}
		if len(r.Verbs) == 0 || verb == "" {
			return r
		}
		for _, v := range r.Verbs {
			if v == verb {
				return r
			}
		}
	}
	return nil
}

func unconditional(typ, reason string) map[string]any {
	key := strings.ToLower(typ[:1]) + typ[1:]
	return map[string]any{"type": typ, key: map[string]any{"reason": reason}}
}

func (s *server) sar(w http.ResponseWriter, in map[string]any) {
	s.mu.Lock()
	s.sars++
	s.mu.Unlock()
	user := str(path(in, "spec", "user"))
	verb := str(path(in, "spec", "resourceAttributes", "verb"))
	res := str(path(in, "spec", "resourceAttributes", "resource"))
	decision := unconditional("NoOpinion", "stand-in: no rule")
	if res == "configmaps" || res == "leases" {
		if r := s.find(user, verb); r != nil {
			if r.Behavior == "http500" {
				http.Error(w, "stand-in: injected failure", http.StatusInternalServerError)
				return
			}
			decision = r.Decision
		}
	}
	// The attributes the apiserver sent are echoed in the reason, so the harness can pin that the
	// name of a create is unknown at authorization time.
	seen := fmt.Sprintf(" [seen verb=%q name=%q]", verb, str(path(in, "spec", "resourceAttributes", "name")))
	handled := map[string]bool{}
	if l, ok := path(in, "spec", "authorizationOptions", "handledDecisionTypes").([]any); ok {
		for _, t := range l {
			handled[str(t)] = true
		}
	}
	status := map[string]any{}
	switch typ := str(decision["type"]); {
	case typ == "Allow":
		status["allowed"], status["reason"] = true, str(path(decision, "allow", "reason"))+seen
	case typ == "Deny":
		status["denied"], status["reason"] = true, str(path(decision, "deny", "reason"))+seen
	case typ == "NoOpinion":
		status["reason"] = str(path(decision, "noOpinion", "reason")) + seen
	case typ == "ConditionsMap" && handled["ConditionsMap"]:
		status["conditionalDecision"] = decision
	case typ == "ConditionsMap":
		// The client cannot handle conditions: fail closed (Deny if there is a Deny condition, else NoOpinion).
		if l, _ := path(decision, "conditionsMap", "denyConditions").([]any); len(l) > 0 {
			status["denied"], status["reason"] = true, "stand-in: failed closed"
		} else {
			status["reason"] = "stand-in: failed closed"
		}
	default:
		status["denied"], status["reason"] = true, "stand-in: unsupported decision type "+typ
	}
	in["status"] = status
	reply(w, in)
}

func (s *server) acr(w http.ResponseWriter, in map[string]any) {
	adm, _ := path(in, "request", "admissionRequest").(map[string]any)
	user := str(path(adm, "userInfo", "username"))
	s.mu.Lock()
	s.acrs[user]++
	s.mu.Unlock()
	if r := s.find(user, ""); r != nil && r.ACRBehavior == "http500" {
		http.Error(w, "stand-in: injected failure", http.StatusInternalServerError)
		return
	} else if r != nil && r.ACRBehavior == "malformed" {
		reply(w, in) // no response set
		return
	}
	cm, _ := path(in, "request", "decision", "conditionsMap").(map[string]any)
	in["response"] = map[string]any{"uid": str(adm["uid"]), "decision": evaluate(cm, adm)}
	reply(w, in)
}

func reply(w http.ResponseWriter, v any) {
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(v)
}

// evaluate implements the conditions-map semantics of the Kubernetes reference implementation
// (authorizer.ConditionsMap.Evaluate): a Deny condition that is true or errors gives Deny, then a
// NoOpinion condition that is true or errors gives NoOpinion, then a true Allow condition gives
// Allow (an erroring Allow condition never allows), else NoOpinion.
func evaluate(cm, adm map[string]any) map[string]any {
	if cm == nil {
		return unconditional("Deny", "stand-in: not a conditions map")
	}
	eval := func(effect string) (applied, errored bool) {
		l, _ := cm[effect+"Conditions"].([]any)
		for _, c := range l {
			v, err := evalCondition(str(path(c, "condition")), adm)
			if err != nil {
				errored = true
			} else if v {
				return true, false
			}
		}
		return false, errored
	}
	if a, e := eval("deny"); a || e {
		return unconditional("Deny", "stand-in: deny condition applied or errored")
	}
	if a, e := eval("noOpinion"); a || e {
		return unconditional("NoOpinion", "stand-in: noOpinion condition applied or errored")
	}
	if a, _ := eval("allow"); a {
		return unconditional("Allow", "stand-in: allow condition applied")
	}
	return unconditional("NoOpinion", "stand-in: no condition matched")
}

func evalCondition(cond string, adm map[string]any) (bool, error) {
	op, arg, _ := strings.Cut(cond, ":")
	// kv compares one key of the labels (field "labels") or data of the object or oldObject.
	kv := func(which, field string) (bool, error) {
		k, v, ok := strings.Cut(arg, "=")
		o, _ := adm[which].(map[string]any)
		if !ok || o == nil {
			return false, fmt.Errorf("cannot evaluate %q on %s", cond, which)
		}
		var m map[string]any
		if field == "labels" {
			m, _ = path(o, "metadata", "labels").(map[string]any)
		} else {
			m, _ = o[field].(map[string]any)
		}
		got, ok := m[k].(string)
		return ok && got == v, nil
	}
	switch op {
	case "true":
		return true, nil
	case "false":
		return false, nil
	case "name-prefix":
		name := str(path(adm["object"], "metadata", "name"))
		if name == "" {
			name = str(adm["name"])
		}
		return strings.HasPrefix(name, arg), nil
	case "label":
		return kv("object", "labels")
	case "old-label":
		return kv("oldObject", "labels")
	case "data":
		return kv("object", "data")
	case "old-data":
		return kv("oldObject", "data")
	case "operation":
		return str(adm["operation"]) == arg, nil
	}
	return false, fmt.Errorf("unsupported condition %q", cond)
}
