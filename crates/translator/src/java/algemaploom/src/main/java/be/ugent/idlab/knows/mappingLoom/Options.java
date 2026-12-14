package be.ugent.idlab.knows.mappingLoom;

import java.util.Map;

import org.json.JSONObject;

/**
 * The options of a translation request.
 *
 * @param language   The language of the mapping: {@code rml-kgc}, {@code rml-io}, {@code r2rml} or {@code shexml}.
 * @param baseIri    The base IRI of every triples map without {@code rml:baseIRI}, or null for
 *                   {@code http://example.org/} ({@code @base} with the legacy translators).
 * @param documentIri The absolute IRI the mapping was read from, or null; it resolves the relative IRIs of the
 *                   mapping document and is no base IRI of the processor.
 * @param optimizer  Switches optimizer rules on or off by their id; a rule without a toggle takes its default.
 * @param translator The translator of an {@code rml-kgc} mapping, {@code canonical} or {@code legacy} (at risk), or
 *                   null for the language's default: the canonical pipeline for {@code rml-kgc}, the legacy
 *                   translator for the others.
 */
public record Options(String language, String baseIri, String documentIri, Map<String, Boolean> optimizer, String translator) {
	public Options {
		optimizer = Map.copyOf(optimizer);
	}

	/**
	 * The options of a language, with the default base IRI, the default optimizer rules and the language's default
	 * translator.
	 */
	public Options(String language) {
		this(language, null, null, Map.of(), null);
	}

	public Options withBaseIri(String baseIri) {
		return new Options(language, baseIri, documentIri, optimizer, translator);
	}

	public Options withDocumentIri(String documentIri) {
		return new Options(language, baseIri, documentIri, optimizer, translator);
	}

	public Options withTranslator(String translator) {
		return new Options(language, baseIri, documentIri, optimizer, translator);
	}

	String toJson() {
		JSONObject json = new JSONObject().put("language", language).put("optimizer", optimizer);
		if (translator != null) {
			json.put("translator", translator);
		}
		if (baseIri != null) {
			json.put("base_iri", baseIri);
		}
		if (documentIri != null) {
			json.put("document_iri", documentIri);
		}
		return json.toString();
	}
}
