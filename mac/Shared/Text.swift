// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

import Foundation

let spanish = Locale.preferredLanguages.first?.hasPrefix("es") ?? false
/// Two-language text, chosen by the system language.
func L(_ es: String, _ en: String) -> String { spanish ? es : en }

extension MaxDocument.Failure {
    var text: String {
        switch self {
        case .notMax: L("No es una escena de 3ds Max. Otros programas (OmniPage, PaperPort) también usan la extensión .max.", "This is not a 3ds Max scene. Other programs (OmniPage, PaperPort) also use the .max extension.")
        case .unknown: L("El contenido no corresponde a ningún formato compatible.", "The contents do not match any supported format.")
        case .sides: L("Faltan los archivos .bin que van junto a este.", "The .bin files that go with this one are missing.")
        case .points: L("Este archivo solo contiene puntos, sin superficies que convertir.", "This file only contains points, with no surfaces to convert.")
        case .old: L("Es una versión del formato demasiado antigua.", "This version of the format is too old.")
        case .compressed: L("La geometría está comprimida con Draco, que todavía no se puede leer.", "The geometry is compressed with Draco, which cannot be read yet.")
        case .damaged: L("El archivo está incompleto o dañado.", "The file is incomplete or damaged.")
        case .empty: L("La escena está vacía.", "The scene is empty.")
        case .unreadable: L("No se puede leer el archivo.", "The file cannot be read.")
        case .nothingToExport: L("No hay ningún objeto visible que convertir.", "There is no visible object to convert.")
        case .exportFailed: L("No se ha podido escribir este formato.", "This format could not be written.")
        }
    }
}
extension MaxDocument.Info.Issue {
    var text: String {
        switch code {
        case "approx": L("\(what): reconstruido de forma aproximada", "\(what): rebuilt approximately")
        case "modifier": L("Modificador «\(what)» no aplicado", "Modifier “\(what)” not applied")
        case "pose": L("\(what): se muestra la pose original, sin deformar", "\(what): shown in its original pose")
        case "compound": L("\(what): se muestra solo su primera pieza", "\(what): only its first part is shown")
        case "object": L("Tipo de objeto «\(what)» no compatible", "Object type “\(what)” not supported")
        case "proxy": L("\(what): la geometría está en otro archivo", "\(what): its geometry is in another file")
        case "xref": L("Referencia externa: está en otro archivo .max", "External reference: stored in another .max file")
        case "boolean": L("Booleana no calculada: se muestra la pieza original", "Boolean not computed: showing the original part")
        case "damaged": L("Datos dañados", "Damaged data")
        case "animation": L("Las animaciones no se convierten: se muestra la pose guardada", "Animations are not converted: the saved pose is shown")
        case "compressed": L("Compresión no compatible: \(what)", "Compression not supported: \(what)")
        default: what
        }
    }
    var serious: Bool { ["object", "proxy", "xref", "damaged", "modifier", "compressed"].contains(code) }
}
