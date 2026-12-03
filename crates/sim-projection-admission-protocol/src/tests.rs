// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::session::ConcreteProjectionVisitor;
use super::*;
use sim_lib_server::encode_transport_frame;
use std::sync::{Arc, RwLock};

fn id(value: &str) -> ContentId {
    Datum::String(value.to_owned())
        .content_id()
        .expect("content identity")
}

fn message(frame: &ServerFrame) -> NativeDescriptorMessage {
    NativeDescriptorMessage {
        bytes: encode_transport_frame(frame).expect("transport frame"),
        descriptors: Vec::new(),
    }
}

fn current(offer: &ParentOffer) -> ChildCurrent {
    let mut providers = vec![id("provider-a"), id("provider-b")];
    providers.sort();
    let mut graphs = vec![id("graph-a"), id("graph-b")];
    graphs.sort();
    let mut current = ChildCurrent {
        attempt: offer.attempt.clone(),
        challenge: offer.challenge.clone(),
        implementation: offer.implementation.clone(),
        complete_input_closure: offer.complete_input_closure.clone(),
        capture: offer.expected_capture.clone(),
        policies: offer.policies.clone(),
        composition: id("pending"),
        configuration_shape: id("shape"),
        providers,
        baseline: id("baseline"),
        graphs,
        closure: id("closure"),
    };
    current.composition = child_composition_id(&current).expect("composition");
    current
}

fn offer() -> ParentOffer {
    ParentOffer::new(
        KernelObjectIdentity {
            device: 3,
            inode: 7,
        },
        id("attempt"),
        id("challenge"),
        id("implementation"),
        id("inputs"),
        id("capture"),
        BTreeSet::from([id("policy")]),
    )
    .expect("offer")
}

#[test]
fn every_statement_round_trips_through_one_canonical_codec() {
    let offer = offer();
    assert_eq!(
        ParentOffer::from_message(message(&offer.frame().unwrap())).unwrap(),
        offer
    );
    let current = current(&offer);
    assert_eq!(
        ChildCurrent::from_message(message(&current.frame().unwrap())).unwrap(),
        current
    );
    let admitted = Admitted::new(
        offer.attempt.clone(),
        offer.challenge.clone(),
        current.identity().unwrap(),
        id("receipt"),
        offer.implementation.clone(),
        offer.complete_input_closure.clone(),
    );
    assert_eq!(
        Admitted::from_message(message(&admitted.frame().unwrap())).unwrap(),
        admitted
    );
    let ack = AdmissionAcknowledged::new(&admitted);
    assert_eq!(
        AdmissionAcknowledged::from_message(message(&ack.frame().unwrap())).unwrap(),
        ack
    );
    let activated = Activated::new(
        admitted.attempt.clone(),
        admitted.challenge.clone(),
        admitted.child_current.clone(),
        admitted.receipt.clone(),
        ack.identity().unwrap(),
    );
    assert_eq!(
        Activated::from_message(message(&activated.frame().unwrap())).unwrap(),
        activated
    );
    let complete = ActivationComplete::new(&activated).unwrap();
    assert_eq!(
        ActivationComplete::from_message(message(&complete.frame().unwrap())).unwrap(),
        complete
    );
}

#[test]
fn envelope_payload_descriptor_and_replay_substitution_refuse() {
    let current = current(&offer());
    let exact = current.frame().unwrap();
    let mut wrong_correlation = exact.clone();
    wrong_correlation.correlate = Some(5);
    assert!(ChildCurrent::from_message(message(&wrong_correlation)).is_err());
    let mut wrong_payload = exact.clone();
    wrong_payload.payload.push(0);
    assert!(ChildCurrent::from_message(message(&wrong_payload)).is_err());
    let with_descriptor = NativeDescriptorMessage {
        bytes: encode_transport_frame(&exact).unwrap(),
        descriptors: vec![std::fs::File::open("/dev/null").unwrap()],
    };
    assert!(ChildCurrent::from_message(with_descriptor).is_err());

    let operation = OperationStatement::new(
        id("attempt"),
        4,
        id("policy"),
        id("implementation"),
        id("inputs"),
        id("receipt"),
    );
    let begin = operation.frame(0, FrameKind::Request, "begin").unwrap();
    assert_eq!(
        OperationStatement::from_begin(message(&begin), 4).unwrap(),
        operation
    );
    assert!(OperationStatement::from_begin(message(&begin), 3).is_err());
    let substituted = OperationStatement::new(
        id("attempt"),
        4,
        id("policy"),
        id("implementation"),
        id("inputs"),
        id("other-receipt"),
    );
    assert_ne!(
        substituted
            .frame(0, FrameKind::Request, "begin")
            .unwrap()
            .payload,
        begin.payload
    );
}

struct TestOwnerEvidence {
    value: Datum,
    current: Arc<RwLock<bool>>,
}

impl TestOwnerEvidence {
    fn new(role: &str, current: Arc<RwLock<bool>>) -> Self {
        Self {
            value: Datum::Node {
                tag: Symbol::qualified("projection-test", role),
                fields: vec![],
            },
            current,
        }
    }

    fn identity(&self) -> ContentId {
        self.value.content_id().expect("owner identity")
    }
}

impl ProjectionOwnedEvidence for TestOwnerEvidence {
    fn canonical(&self) -> Result<Datum, CliError> {
        self.reobserve_current()?;
        Ok(self.value.clone())
    }

    fn reobserve_current(&self) -> Result<(), CliError> {
        if *self.current.read().expect("current read") {
            Ok(())
        } else {
            Err(CliError::new("test projection owner is not current"))
        }
    }

    fn while_current(&self, action: &mut dyn FnMut()) -> Result<(), CliError> {
        let current = self.current.read().expect("current read");
        if !*current {
            return Err(CliError::new("test projection owner is not current"));
        }
        action();
        Ok(())
    }
}

struct TestShape(TestOwnerEvidence);

impl ProjectionOwnedEvidence for TestShape {
    fn canonical(&self) -> Result<Datum, CliError> {
        self.0.canonical()
    }
    fn reobserve_current(&self) -> Result<(), CliError> {
        self.0.reobserve_current()
    }
    fn while_current(&self, action: &mut dyn FnMut()) -> Result<(), CliError> {
        self.0.while_current(action)
    }
}

impl ProjectionConfigurationShapeEvidence for TestShape {
    fn verify_configuration(&self, configuration: &Datum) -> Result<(), CliError> {
        self.reobserve_current()?;
        if configuration == &Datum::String("selected".to_owned()) {
            Ok(())
        } else {
            Err(CliError::new("test configuration was substituted"))
        }
    }
}

fn complete_composition(
    visitor: &mut ConcreteProjectionVisitor<'_>,
    current: &Arc<RwLock<bool>>,
    policy: &TestOwnerEvidence,
) -> Result<(), CliError> {
    visitor.configuration_shape(
        &Datum::String("selected".to_owned()),
        &TestShape(TestOwnerEvidence::new("shape", Arc::clone(current))),
    )?;
    visitor.provider_registration(&TestOwnerEvidence::new("provider", Arc::clone(current)))?;
    visitor.selected_policy(policy)?;
    visitor.baseline_membership(&TestOwnerEvidence::new("baseline", Arc::clone(current)))?;
    visitor.graph_owner(&TestOwnerEvidence::new("graph", Arc::clone(current)))?;
    visitor.federated_closure(&TestOwnerEvidence::new("closure", Arc::clone(current)))?;
    Ok(())
}

#[test]
fn actual_c_observation_binds_full_composition_and_owner_currentness() {
    let current = Arc::new(RwLock::new(true));
    let policy = TestOwnerEvidence::new("policy", Arc::clone(&current));
    let policies = BTreeSet::from([policy.identity()]);
    let mut visitor = ConcreteProjectionVisitor::new(&policies);
    complete_composition(&mut visitor, &current, &policy).unwrap();
    assert!(visitor.snapshot().is_ok());

    let substituted = TestOwnerEvidence::new("substituted", Arc::clone(&current));
    let substituted_policies = BTreeSet::from([substituted.identity()]);
    let mut visitor = ConcreteProjectionVisitor::new(&substituted_policies);
    complete_composition(&mut visitor, &current, &policy).unwrap();
    assert!(visitor.snapshot().is_err());

    let mut visitor = ConcreteProjectionVisitor::new(&policies);
    *current.write().expect("current write") = false;
    assert!(visitor.selected_policy(&policy).is_err());
}

#[test]
fn actual_c_composition_canonicalizes_provider_and_graph_order() {
    let current = Arc::new(RwLock::new(true));
    let policy = TestOwnerEvidence::new("policy", Arc::clone(&current));
    let policies = BTreeSet::from([policy.identity()]);
    let provider_a = TestOwnerEvidence::new("provider-a", Arc::clone(&current));
    let provider_b = TestOwnerEvidence::new("provider-b", Arc::clone(&current));
    let graph_a = TestOwnerEvidence::new("graph-a", Arc::clone(&current));
    let graph_b = TestOwnerEvidence::new("graph-b", Arc::clone(&current));

    let mut first = ConcreteProjectionVisitor::new(&policies);
    complete_composition(&mut first, &current, &policy).unwrap();
    first.provider_registration(&provider_a).unwrap();
    first.provider_registration(&provider_b).unwrap();
    first.graph_owner(&graph_a).unwrap();
    first.graph_owner(&graph_b).unwrap();

    let mut reversed = ConcreteProjectionVisitor::new(&policies);
    complete_composition(&mut reversed, &current, &policy).unwrap();
    reversed.provider_registration(&provider_b).unwrap();
    reversed.provider_registration(&provider_a).unwrap();
    reversed.graph_owner(&graph_b).unwrap();
    reversed.graph_owner(&graph_a).unwrap();
    assert_eq!(first.snapshot().unwrap(), reversed.snapshot().unwrap());
}

struct TestFactory {
    capture: ContentId,
    current: Arc<RwLock<bool>>,
    policy: TestOwnerEvidence,
}

impl ProjectionFactoryCapture for TestFactory {
    fn projection_capture(&self) -> &ContentId {
        &self.capture
    }

    fn visit_projection_evidence<V: ProjectionFactoryEvidenceVisitor + ?Sized>(
        &self,
        visitor: &mut V,
    ) -> Result<(), CliError> {
        visitor.configuration_shape(
            &Datum::String("selected".to_owned()),
            &TestShape(TestOwnerEvidence::new("shape", Arc::clone(&self.current))),
        )?;
        visitor.provider_registration(&TestOwnerEvidence::new(
            "provider",
            Arc::clone(&self.current),
        ))?;
        visitor.selected_policy(&self.policy)?;
        visitor.baseline_membership(&TestOwnerEvidence::new(
            "baseline",
            Arc::clone(&self.current),
        ))?;
        visitor.graph_owner(&TestOwnerEvidence::new("graph", Arc::clone(&self.current)))?;
        visitor.federated_closure(&TestOwnerEvidence::new(
            "closure",
            Arc::clone(&self.current),
        ))?;
        visitor.complete()?;
        Ok(())
    }

    fn with_projection_evidence_current<T, V: ProjectionFactoryEvidenceVisitor + ?Sized>(
        &self,
        visitor: &mut V,
        action: impl FnOnce() -> T,
    ) -> Result<T, CliError> {
        if !*self.current.read().expect("current read") {
            return Err(CliError::new("test factory is not current"));
        }
        self.visit_projection_evidence(visitor)?;
        Ok(action())
    }
}

#[test]
fn observe_retains_the_factory_capture_and_reruns_only_while_current() {
    let current = Arc::new(RwLock::new(true));
    let policy = TestOwnerEvidence::new("policy", Arc::clone(&current));
    let policies = BTreeSet::from([policy.identity()]);
    let capture = id("capture");
    let observed = ProjectionChildFactoryObservation::observe(
        TestFactory {
            capture: capture.clone(),
            current: Arc::clone(&current),
            policy,
        },
        policies.clone(),
    )
    .expect("observation");
    assert_eq!(observed.factory.projection_capture(), &capture);
    assert_eq!(
        observed
            .while_current(&capture, &policies, || 7)
            .expect("current action"),
        7
    );
    *current.write().expect("current write") = false;
    assert!(observed.while_current(&capture, &policies, || 7).is_err());
}

#[test]
fn observe_refuses_an_empty_policy_set() {
    let current = Arc::new(RwLock::new(true));
    let policy = TestOwnerEvidence::new("policy", Arc::clone(&current));
    let observed = ProjectionChildFactoryObservation::observe(
        TestFactory {
            capture: id("capture"),
            current,
            policy,
        },
        BTreeSet::new(),
    );
    assert!(observed.is_err());
}
