# max_deliver : valeur « sans limite » (JetStream)

Date : 2026-12-09

## Réponse

`-1` signifie livraisons sans limite. C'est le défaut du serveur.

Le serveur remplace `0` (champ absent ou zéro) par `-1`. Il remplace aussi toute valeur inférieure à -1 par -1 (en mode pédant, il renvoie une erreur « max_deliver must be set to -1 »).

Donc l'hypothèse tient : ne pas envoyer le champ (`#[serde(default, skip_serializing_if = "is_default")]` sur le champ `max_deliver` de `pull::Config`, `async-nats-0.53.0/src/jetstream/consumer/pull.rs:2629`, source locale) donne -1 côté serveur. Envoyer -1 explicitement donne le même résultat ; le code envoie `-1` explicitement.

## Preuves

- Défaut et sens de -1, doc officielle : « The default is -1 (redeliver until acknowledged). Messages that have reached the maximum delivery count will stay in the stream. » https://raw.githubusercontent.com/nats-io/nats.docs/master/nats-concepts/jetstream/consumers.md
- Même défaut, doc 2.15 : « The default is -1, which means no limit. » https://docs.nats.io/learn/jetstream/acknowledgment
- Code serveur, `setConsumerConfigDefaults` : `if config.MaxDeliver == 0 || config.MaxDeliver < -1 { ... config.MaxDeliver = -1 }`, commentaire « Setup default of -1, meaning no limit for MaxDeliver ». https://raw.githubusercontent.com/nats-io/nats-server/main/server/consumer.go (branche main, lue par WebFetch : résumé, pas texte brut).
- Code serveur, `updateConfig` : « MaxDeliver is negative (-1) when infinite. » Même fichier.

## Modifiable sur un consommateur existant : oui

- Tableau de configuration, colonne `Editable` : MaxDeliver = Yes (depuis 2.2.0). https://raw.githubusercontent.com/nats-io/nats.docs/master/nats-concepts/jetstream/consumers.md
- Code serveur : `MaxDeliver` n'est pas dans la liste des champs refusés par `checkNewConsumerConfig`. `updateConfig` applique le changement. Même fichier consumer.go.
- Contrainte : si `BackOff` est défini et `MaxDeliver != -1`, la longueur de `BackOff` doit rester ≤ `MaxDeliver`, sinon erreur `JSConsumerMaxDeliverBackoffError`. Avec -1, pas de contrainte.

## Limites de la preuve

- La page docs.nats.io/nats-concepts/jetstream/consumers n'a pas rendu le tableau ; la source retenue est son fichier Markdown sur GitHub (dépôt nats.docs, branche master), qui n'est pas versionné 2.15.
- Le code serveur vient de la branche `main`, pas du tag 2.15 : non confirmé pour le tag exact.
- Un abaissement de MaxDeliver sous le compteur d'un message en cours a eu un défaut d'avis corrigé côté serveur : https://github.com/nats-io/nats-server/issues/7148
