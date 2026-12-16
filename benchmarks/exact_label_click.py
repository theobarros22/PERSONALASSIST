"""Offline benchmark: PYTHONPATH=src python benchmarks/exact_label_click.py."""

import time
from types import SimpleNamespace
from freefall.elements import ElementTable
from freefall.instant import exact_label_click

# Recorded requests and expected eligibility, with synthetic accessibility tables.
LABELS = [
    "Save",
    "Cancel",
    "Send",
    "Open",
    "Close",
    "Search",
    "Apply",
    "Next",
    "Salvar",
    "Cancelar",
    "Enviar",
    "Abrir",
    "Fechar",
    "Pesquisar",
    "Aplicar",
    "Próximo",
]
CASES = [(f"click {label}", [label], True) for label in LABELS[:8]]
CASES += [(f"clique em {label}", [label], True) for label in LABELS[8:]]
CASES += [(f"click {label}", ["Other"], False) for label in LABELS[:8]]
CASES += [(f"click {label}", [label, label], False) for label in LABELS[:4]]
CASES += [(f"click {label} and close", [label + " and close"], False) for label in LABELS[:4]]
FRAME = SimpleNamespace(seq=1, width=100, height=100)


def run(enabled):
    cases = [
        (
            request,
            ElementTable(
                "bench", 1, 100, 100, {i: {"role": "AXButton", "title": name} for i, name in enumerate(names, 1)}
            ),
            expected,
        )
        for request, names, expected in CASES
    ]
    start = time.perf_counter()
    results = []
    for _ in range(1000):
        results = [
            (bool(exact_label_click(request, tree, FRAME, enabled=enabled)), expected)
            for request, tree, expected in cases
        ]
    elapsed = (time.perf_counter() - start) * 1e6 / (len(cases) * 1000)
    correct = sum(actual == (expected if enabled else False) for actual, expected in results)
    false_positive = sum(actual and not expected for actual, expected in results)
    print(
        f"enabled={enabled} requests={len(cases)} accuracy={correct}/{len(cases)} false_positives={false_positive} mean_us={elapsed:.2f}"
    )


if __name__ == "__main__":
    run(False)
    run(True)
