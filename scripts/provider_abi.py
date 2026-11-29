# SPDX-License-Identifier: AGPL-3.0-or-later
"""Compare the ABI declared by a consumer with the descriptor Plugify loads."""


def enum_values(enum):
    return {item["name"]: item["value"] for item in enum["values"]}


def signature(method):
    def kind(part):
        prototype, enum = part.get("prototype"), part.get("enum")
        if isinstance(prototype, dict):
            prototype = (prototype["name"], signature(prototype))
        if isinstance(enum, dict):
            enum = (enum["name"], enum_values(enum))
        return part["type"], bool(part.get("ref")), prototype, enum

    return (
        method.get("funcName", method["name"]),
        method.get("callConv"), method.get("varIndex", 255),
        kind(method["retType"]), tuple(map(kind, method.get("paramTypes", []))),
    )


def check_abi(provider, consumer):
    if provider["name"] != consumer["name"]:
        raise ValueError(f"Expected {consumer['name']}, got {provider['name']}")

    for field in ("methods", "prototypes"):
        actual = {entry["name"]: entry for entry in provider.get(field, [])}
        for entry in consumer.get(field, []):
            found = actual.get(entry["name"])
            if (found is None or (field == "methods" and "funcName" in entry and "funcName" not in found)
                    or signature(found) != signature(entry)):
                raise ValueError(f"{provider['name']} ABI mismatch: {field} {entry['name']}")

    available_enums = {entry["name"]: enum_values(entry) for entry in provider.get("enums", [])}
    for entry in consumer.get("enums", []):
        values = available_enums.get(entry["name"])
        if values is None or not enum_values(entry).items() <= values.items():
            raise ValueError(f"{provider['name']} ABI mismatch: enums {entry['name']}")
