let wasm_bindgen = (function(exports) {
    let script_src;
    if (typeof document !== 'undefined' && document.currentScript !== null) {
        script_src = new URL(document.currentScript.src, location.href).toString();
    }
    function __wbg_get_imports() {
        const import0 = {
            __proto__: null,
            __wbg___wbindgen_debug_string_dc1dadd35b3e7e2d: function(arg0, arg1) {
                const ret = debugString(arg1);
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg___wbindgen_is_function_4c000aa02c8b9599: function(arg0) {
                const ret = typeof(arg0) === 'function';
                return ret;
            },
            __wbg___wbindgen_is_object_4d0b3e7add4a4675: function(arg0) {
                const val = arg0;
                const ret = typeof(val) === 'object' && val !== null;
                return ret;
            },
            __wbg___wbindgen_is_undefined_d7900680c4b516fa: function(arg0) {
                const ret = arg0 === undefined;
                return ret;
            },
            __wbg___wbindgen_jsval_eq_a6eb8430514a3851: function(arg0, arg1) {
                const ret = arg0 === arg1;
                return ret;
            },
            __wbg___wbindgen_jsval_loose_eq_922a1281bffd8150: function(arg0, arg1) {
                const ret = arg0 == arg1;
                return ret;
            },
            __wbg___wbindgen_number_get_b43464d9a51bf96f: function(arg0, arg1) {
                const obj = arg1;
                const ret = typeof(obj) === 'number' ? obj : undefined;
                getDataViewMemory0().setFloat64((arg0 >>> 0) + 8 * 1, isLikeNone(ret) ? 0 : ret, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, !isLikeNone(ret), true);
            },
            __wbg___wbindgen_string_get_79aced79d7fa0b56: function(arg0, arg1) {
                const obj = arg1;
                const ret = typeof(obj) === 'string' ? obj : undefined;
                var ptr1 = isLikeNone(ret) ? 0 : passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                var len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg___wbindgen_throw_a69a1cfc42edeaa0: function(arg0, arg1) {
                throw new Error(getStringFromWasm0(arg0, arg1));
            },
            __wbg__wbg_cb_unref_9baf4a35d4541521: function(arg0) {
                arg0._wbg_cb_unref();
            },
            __wbg_activeElement_0ddd708fa0093b25: function(arg0) {
                const ret = arg0.activeElement;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_activeElement_e729f82607073c05: function(arg0) {
                const ret = arg0.activeElement;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_addEventListener_0fad31a048c5ebb4: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4) {
                arg0.addEventListener(getStringFromWasm0(arg1, arg2), arg3, arg4 !== 0);
            }, arguments); },
            __wbg_altKey_318b3d406d01c486: function(arg0) {
                const ret = arg0.altKey;
                return ret;
            },
            __wbg_appendChild_ad0b6be786fa3d3c: function() { return handleError(function (arg0, arg1) {
                const ret = arg0.appendChild(arg1);
                return ret;
            }, arguments); },
            __wbg_assignedNodes_8d1a88e4cb77f3f0: function(arg0) {
                const ret = arg0.assignedNodes();
                return ret;
            },
            __wbg_assignedSlot_56c42257b74c6989: function(arg0) {
                const ret = arg0.assignedSlot;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_attachShadow_cb8f021e7ba6de08: function() { return handleError(function (arg0, arg1) {
                const ret = arg0.attachShadow(arg1);
                return ret;
            }, arguments); },
            __wbg_blur_97c0ec0bd1a9595f: function() { return handleError(function (arg0) {
                arg0.blur();
            }, arguments); },
            __wbg_body_954881276f2731ba: function(arg0) {
                const ret = arg0.body;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_button_a340f3c609c91abe: function(arg0) {
                const ret = arg0.button;
                return ret;
            },
            __wbg_call_a3262fb19e5defc3: function() { return handleError(function (arg0, arg1, arg2) {
                const ret = arg0.call(arg1, arg2);
                return ret;
            }, arguments); },
            __wbg_checked_7cb0c6d85264a64d: function(arg0) {
                const ret = arg0.checked;
                return ret;
            },
            __wbg_children_6194d3c4fd003a3e: function(arg0) {
                const ret = arg0.children;
                return ret;
            },
            __wbg_className_b22f8d8597ed3392: function(arg0, arg1) {
                const ret = arg1.className;
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg_click_e752e8ab8f11b843: function(arg0) {
                arg0.click();
            },
            __wbg_clientHeight_c63071c58c9ad0ca: function(arg0) {
                const ret = arg0.clientHeight;
                return ret;
            },
            __wbg_clientWidth_0b6562f8045cb810: function(arg0) {
                const ret = arg0.clientWidth;
                return ret;
            },
            __wbg_clientX_a6e74fd1a6c6b8f3: function(arg0) {
                const ret = arg0.clientX;
                return ret;
            },
            __wbg_clipboard_786e4af35cbfa58f: function(arg0) {
                const ret = arg0.clipboard;
                return ret;
            },
            __wbg_close_deedea2b7f3905f9: function(arg0) {
                arg0.close();
            },
            __wbg_closest_99f74b376cf8bcbf: function() { return handleError(function (arg0, arg1, arg2) {
                const ret = arg0.closest(getStringFromWasm0(arg1, arg2));
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            }, arguments); },
            __wbg_composedPath_68d5fdfbda92eec0: function(arg0) {
                const ret = arg0.composedPath();
                return ret;
            },
            __wbg_contains_ec1ab873d73addb2: function(arg0, arg1) {
                const ret = arg0.contains(arg1);
                return ret;
            },
            __wbg_createElement_8706dc39bcfdd837: function() { return handleError(function (arg0, arg1, arg2) {
                const ret = arg0.createElement(getStringFromWasm0(arg1, arg2));
                return ret;
            }, arguments); },
            __wbg_createObjectURL_d058e9fa20ce40f4: function() { return handleError(function (arg0, arg1) {
                const ret = URL.createObjectURL(arg1);
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            }, arguments); },
            __wbg_ctrlKey_668757c8822d0b8f: function(arg0) {
                const ret = arg0.ctrlKey;
                return ret;
            },
            __wbg_ctrlKey_6a457f83c7d6a5ed: function(arg0) {
                const ret = arg0.ctrlKey;
                return ret;
            },
            __wbg_defaultPrevented_c373019b7126f03e: function(arg0) {
                const ret = arg0.defaultPrevented;
                return ret;
            },
            __wbg_deleteProperty_8638901ff2134d57: function() { return handleError(function (arg0, arg1) {
                const ret = Reflect.deleteProperty(arg0, arg1);
                return ret;
            }, arguments); },
            __wbg_deltaMode_6803123301f6f1f8: function(arg0) {
                const ret = arg0.deltaMode;
                return ret;
            },
            __wbg_deltaX_ba19687f59886277: function(arg0) {
                const ret = arg0.deltaX;
                return ret;
            },
            __wbg_deltaY_413464fac694c5b7: function(arg0) {
                const ret = arg0.deltaY;
                return ret;
            },
            __wbg_detail_5b336f4193d3fb39: function(arg0) {
                const ret = arg0.detail;
                return ret;
            },
            __wbg_disconnect_7a5647126e53476a: function(arg0) {
                arg0.disconnect();
            },
            __wbg_dispatchEvent_fb7e850f2d6badc3: function() { return handleError(function (arg0, arg1) {
                const ret = arg0.dispatchEvent(arg1);
                return ret;
            }, arguments); },
            __wbg_documentElement_f974a4fe1787d9eb: function(arg0) {
                const ret = arg0.documentElement;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_document_57ebcbd4f26217d1: function(arg0) {
                const ret = arg0.document;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_error_bdcb7487ee87101c: function(arg0) {
                console.error(arg0);
            },
            __wbg_firstChild_688cfa178fb4cc5b: function(arg0) {
                const ret = arg0.firstChild;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_firstElementChild_8903711bccd906aa: function(arg0) {
                const ret = arg0.firstElementChild;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_firstElementChild_df5fa7754503b49c: function(arg0) {
                const ret = arg0.firstElementChild;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_focus_47bc399552d77bfa: function() { return handleError(function (arg0) {
                arg0.focus();
            }, arguments); },
            __wbg_focus_633166dd40452eab: function() { return handleError(function (arg0) {
                arg0.focus();
            }, arguments); },
            __wbg_focus_cf93a266269165b6: function() { return handleError(function (arg0, arg1) {
                arg0.focus(arg1);
            }, arguments); },
            __wbg_getAttribute_66d8b86d3b6ebf88: function(arg0, arg1, arg2, arg3) {
                const ret = arg1.getAttribute(getStringFromWasm0(arg2, arg3));
                var ptr1 = isLikeNone(ret) ? 0 : passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                var len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg_getBoundingClientRect_ae727aef4c0bb590: function(arg0) {
                const ret = arg0.getBoundingClientRect();
                return ret;
            },
            __wbg_getClientRects_4a5110bb42af2ad0: function(arg0) {
                const ret = arg0.getClientRects();
                return ret;
            },
            __wbg_getComputedStyle_dee70e4bd4e7b460: function() { return handleError(function (arg0, arg1) {
                const ret = arg0.getComputedStyle(arg1);
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            }, arguments); },
            __wbg_getPropertyPriority_0c22140f7cae6c54: function(arg0, arg1, arg2, arg3) {
                const ret = arg1.getPropertyPriority(getStringFromWasm0(arg2, arg3));
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg_getPropertyValue_0ae5a48121a1aea9: function() { return handleError(function (arg0, arg1, arg2, arg3) {
                const ret = arg1.getPropertyValue(getStringFromWasm0(arg2, arg3));
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            }, arguments); },
            __wbg_getRootNode_a56a8c7d8a1e7870: function(arg0) {
                const ret = arg0.getRootNode();
                return ret;
            },
            __wbg_get_7fc740d84c515190: function(arg0, arg1) {
                const ret = arg0[arg1 >>> 0];
                return ret;
            },
            __wbg_get_f60da4b03334108f: function() { return handleError(function (arg0, arg1) {
                const ret = Reflect.get(arg0, arg1);
                return ret;
            }, arguments); },
            __wbg_get_unchecked_d336d9096ad9175f: function(arg0, arg1) {
                const ret = arg0[arg1 >>> 0];
                return ret;
            },
            __wbg_hasAttribute_3d764ffaa0893482: function(arg0, arg1, arg2) {
                const ret = arg0.hasAttribute(getStringFromWasm0(arg1, arg2));
                return ret;
            },
            __wbg_height_49b391cff3dc4a7f: function(arg0) {
                const ret = arg0.height;
                return ret;
            },
            __wbg_hidden_fb0b1ad8dc086297: function(arg0) {
                const ret = arg0.hidden;
                return ret;
            },
            __wbg_host_ce3fa656392d484d: function(arg0) {
                const ret = arg0.host;
                return ret;
            },
            __wbg_id_8140ed1899b54381: function(arg0, arg1) {
                const ret = arg1.id;
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg_insertBefore_38c19142703dd69c: function() { return handleError(function (arg0, arg1, arg2) {
                const ret = arg0.insertBefore(arg1, arg2);
                return ret;
            }, arguments); },
            __wbg_instanceof_Document_44f3e020c017ae5d: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof Document;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_DomException_04ef1781769253e6: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof DOMException;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_Element_a774e428da2f8974: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof Element;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_FocusEvent_a0dac488b49db484: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof FocusEvent;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_HtmlButtonElement_e3f9a999bf1ab4a5: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof HTMLButtonElement;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_HtmlDialogElement_99fdb43397ceb132: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof HTMLDialogElement;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_HtmlElement_06240f2f56c5aa38: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof HTMLElement;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_HtmlInputElement_bda489491ec43f55: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof HTMLInputElement;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_HtmlOptionElement_eeadfbc9c716a052: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof HTMLOptionElement;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_HtmlSelectElement_c04e40f7b4f30371: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof HTMLSelectElement;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_HtmlSlotElement_57b954b61d751e4e: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof HTMLSlotElement;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_HtmlTextAreaElement_65fc3f3ea26328f7: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof HTMLTextAreaElement;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_KeyboardEvent_74f6132f474727a5: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof KeyboardEvent;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_MouseEvent_fbf43949cdf43f88: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof MouseEvent;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_Node_827ba6327b474db0: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof Node;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_PointerEvent_ffaacd07074e8845: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof PointerEvent;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_ShadowRoot_fa832065f680c18c: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof ShadowRoot;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_SvgElement_13927e2a3e553d0b: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof SVGElement;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_UiEvent_9792733feb27edcf: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof UIEvent;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_WheelEvent_e6463b7f45cfa25c: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof WheelEvent;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_instanceof_Window_e13d1aa68bf947d7: function(arg0) {
                let result;
                try {
                    result = arg0 instanceof Window;
                } catch (_) {
                    result = false;
                }
                const ret = result;
                return ret;
            },
            __wbg_isComposing_9d1d5ba32186595f: function(arg0) {
                const ret = arg0.isComposing;
                return ret;
            },
            __wbg_isConnected_8dbcae0e92dec4f9: function(arg0) {
                const ret = arg0.isConnected;
                return ret;
            },
            __wbg_isPrimary_639e12ec119f444a: function(arg0) {
                const ret = arg0.isPrimary;
                return ret;
            },
            __wbg_isSameNode_4c19684ded18a32f: function(arg0, arg1) {
                const ret = arg0.isSameNode(arg1);
                return ret;
            },
            __wbg_is_1cee7bc35f8a4162: function(arg0, arg1) {
                const ret = Object.is(arg0, arg1);
                return ret;
            },
            __wbg_item_6697aa6f4e1dc821: function(arg0, arg1) {
                const ret = arg0.item(arg1 >>> 0);
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_keyCode_2b9c922e547e322b: function(arg0) {
                const ret = arg0.keyCode;
                return ret;
            },
            __wbg_key_dc8e49572b6cc25b: function(arg0, arg1) {
                const ret = arg1.key;
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg_lastElementChild_22ede93afe9e4632: function(arg0) {
                const ret = arg0.lastElementChild;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_left_bab5ef66fc631ddd: function(arg0) {
                const ret = arg0.left;
                return ret;
            },
            __wbg_length_11b65c82140d20ca: function(arg0) {
                const ret = arg0.length;
                return ret;
            },
            __wbg_length_5dc4bc406ca3e31a: function(arg0) {
                const ret = arg0.length;
                return ret;
            },
            __wbg_length_b759258cbcb7eee4: function(arg0) {
                const ret = arg0.length;
                return ret;
            },
            __wbg_length_dd62b43b1ad4d9ed: function(arg0) {
                const ret = arg0.length;
                return ret;
            },
            __wbg_localName_5f9e212feb513001: function(arg0, arg1) {
                const ret = arg1.localName;
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg_matches_5cdfb7819f4a3560: function() { return handleError(function (arg0, arg1, arg2) {
                const ret = arg0.matches(getStringFromWasm0(arg1, arg2));
                return ret;
            }, arguments); },
            __wbg_message_eb8f2af323432adb: function(arg0, arg1) {
                const ret = arg1.message;
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg_metaKey_71e5a894bb3755e2: function(arg0) {
                const ret = arg0.metaKey;
                return ret;
            },
            __wbg_metaKey_b21d972499e91b52: function(arg0) {
                const ret = arg0.metaKey;
                return ret;
            },
            __wbg_name_f22abc5d6e16f586: function(arg0, arg1) {
                const ret = arg1.name;
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg_navigator_23cd02b802c98eee: function(arg0) {
                const ret = arg0.navigator;
                return ret;
            },
            __wbg_new_166efed4a7b2e242: function() { return handleError(function (arg0) {
                const ret = new ResizeObserver(arg0);
                return ret;
            }, arguments); },
            __wbg_new_44f0cf2f4d032993: function() { return handleError(function () {
                const ret = new CSSStyleSheet();
                return ret;
            }, arguments); },
            __wbg_new_6c8302ee24a11b7b: function() {
                const ret = new Object();
                return ret;
            },
            __wbg_new_707fb093a71492f9: function(arg0, arg1) {
                try {
                    var state0 = {a: arg0, b: arg1};
                    var cb0 = (arg0, arg1) => {
                        const a = state0.a;
                        state0.a = 0;
                        try {
                            return __wasm_bindgen_func_elem_1194(a, state0.b, arg0, arg1);
                        } finally {
                            state0.a = a;
                        }
                    };
                    const ret = new Promise(cb0);
                    return ret;
                } finally {
                    state0.a = 0;
                }
            },
            __wbg_new_from_slice_b5529499a248b8b0: function(arg0, arg1) {
                const ret = new Uint8Array(getArrayU8FromWasm0(arg0, arg1));
                return ret;
            },
            __wbg_new_with_event_init_dict_33a1d43256e86b28: function() { return handleError(function (arg0, arg1, arg2) {
                const ret = new Event(getStringFromWasm0(arg0, arg1), arg2);
                return ret;
            }, arguments); },
            __wbg_new_with_keyboard_event_init_dict_f9bd569d431df2ce: function() { return handleError(function (arg0, arg1, arg2) {
                const ret = new KeyboardEvent(getStringFromWasm0(arg0, arg1), arg2);
                return ret;
            }, arguments); },
            __wbg_new_with_u8_array_sequence_2cf3cda96874186b: function() { return handleError(function (arg0) {
                const ret = new Blob(arg0);
                return ret;
            }, arguments); },
            __wbg_nextElementSibling_336af126cfd55cae: function(arg0) {
                const ret = arg0.nextElementSibling;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_nextSibling_d16af556d977ef6c: function(arg0) {
                const ret = arg0.nextSibling;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_now_ea03cbb2738e8d99: function(arg0) {
                const ret = arg0.now();
                return ret;
            },
            __wbg_observe_a7defe4492e449e9: function(arg0, arg1) {
                arg0.observe(arg1);
            },
            __wbg_of_298433cef350a21f: function(arg0) {
                const ret = Array.of(arg0);
                return ret;
            },
            __wbg_offsetHeight_21d6e8b28e672e97: function(arg0) {
                const ret = arg0.offsetHeight;
                return ret;
            },
            __wbg_offsetLeft_85e564ce7d0f0f8f: function(arg0) {
                const ret = arg0.offsetLeft;
                return ret;
            },
            __wbg_offsetWidth_fb822739ed8b3464: function(arg0) {
                const ret = arg0.offsetWidth;
                return ret;
            },
            __wbg_open_257b6ba25d293998: function(arg0) {
                const ret = arg0.open;
                return ret;
            },
            __wbg_options_a745fedc2fd08293: function(arg0) {
                const ret = arg0.options;
                return ret;
            },
            __wbg_ownerDocument_02b281b178f6dcb0: function(arg0) {
                const ret = arg0.ownerDocument;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_parentElement_b1655923a4bc78d9: function(arg0) {
                const ret = arg0.parentElement;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_parentNode_ebd198b217956901: function(arg0) {
                const ret = arg0.parentNode;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_performance_a46869dcab84712c: function(arg0) {
                const ret = arg0.performance;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_pointerId_1186a6c5ac75997f: function(arg0) {
                const ret = arg0.pointerId;
                return ret;
            },
            __wbg_preventDefault_14833ea7ff4143f8: function(arg0) {
                arg0.preventDefault();
            },
            __wbg_querySelector_1bb510490c275978: function() { return handleError(function (arg0, arg1, arg2) {
                const ret = arg0.querySelector(getStringFromWasm0(arg1, arg2));
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            }, arguments); },
            __wbg_queueMicrotask_843aafe15bfde377: function(arg0) {
                queueMicrotask(arg0);
            },
            __wbg_queueMicrotask_c19a6b73770c75b9: function(arg0, arg1) {
                arg0.queueMicrotask(arg1);
            },
            __wbg_queueMicrotask_ecc9d783687d74a2: function(arg0) {
                const ret = arg0.queueMicrotask;
                return ret;
            },
            __wbg_readText_4f0cc9a5fb61b24f: function(arg0) {
                const ret = arg0.readText();
                return ret;
            },
            __wbg_relatedTarget_72603a777b33a4fb: function(arg0) {
                const ret = arg0.relatedTarget;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_releasePointerCapture_5b25062342c378b3: function() { return handleError(function (arg0, arg1) {
                arg0.releasePointerCapture(arg1);
            }, arguments); },
            __wbg_removeAttribute_ccfe4280b03351c5: function() { return handleError(function (arg0, arg1, arg2) {
                arg0.removeAttribute(getStringFromWasm0(arg1, arg2));
            }, arguments); },
            __wbg_removeChild_7628bdc60a73dc57: function() { return handleError(function (arg0, arg1) {
                const ret = arg0.removeChild(arg1);
                return ret;
            }, arguments); },
            __wbg_removeEventListener_f24c21b2a997f6f5: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4) {
                arg0.removeEventListener(getStringFromWasm0(arg1, arg2), arg3, arg4 !== 0);
            }, arguments); },
            __wbg_removeProperty_6f4bb7cb64ab039a: function() { return handleError(function (arg0, arg1, arg2, arg3) {
                const ret = arg1.removeProperty(getStringFromWasm0(arg2, arg3));
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            }, arguments); },
            __wbg_remove_2550ded662e2a6da: function(arg0) {
                arg0.remove();
            },
            __wbg_repeat_82ca46f66d336066: function(arg0) {
                const ret = arg0.repeat;
                return ret;
            },
            __wbg_replaceSync_0bd4107c10c9748a: function() { return handleError(function (arg0, arg1, arg2) {
                arg0.replaceSync(getStringFromWasm0(arg1, arg2));
            }, arguments); },
            __wbg_resolve_7beb272f3dce1fba: function(arg0) {
                const ret = Promise.resolve(arg0);
                return ret;
            },
            __wbg_revokeObjectURL_f9d2a66eb0a19e70: function() { return handleError(function (arg0, arg1) {
                URL.revokeObjectURL(getStringFromWasm0(arg0, arg1));
            }, arguments); },
            __wbg_scrollHeight_23fd8d57080b8c69: function(arg0) {
                const ret = arg0.scrollHeight;
                return ret;
            },
            __wbg_scrollIntoView_77ec92fb26d9c927: function(arg0, arg1) {
                arg0.scrollIntoView(arg1);
            },
            __wbg_scrollLeft_0e66fba0e133634d: function(arg0) {
                const ret = arg0.scrollLeft;
                return ret;
            },
            __wbg_scrollTop_bfd1ca162f460930: function(arg0) {
                const ret = arg0.scrollTop;
                return ret;
            },
            __wbg_scrollWidth_329d8bca0fbf793b: function(arg0) {
                const ret = arg0.scrollWidth;
                return ret;
            },
            __wbg_selectedIndex_fcf0b4d4e863474c: function(arg0) {
                const ret = arg0.selectedIndex;
                return ret;
            },
            __wbg_selectionDirection_195ae3ef90bed89e: function() { return handleError(function (arg0, arg1) {
                const ret = arg1.selectionDirection;
                var ptr1 = isLikeNone(ret) ? 0 : passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                var len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            }, arguments); },
            __wbg_selectionDirection_5f3f29e3a9934c05: function() { return handleError(function (arg0, arg1) {
                const ret = arg1.selectionDirection;
                var ptr1 = isLikeNone(ret) ? 0 : passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                var len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            }, arguments); },
            __wbg_selectionEnd_844a137ee3c47ae8: function() { return handleError(function (arg0) {
                const ret = arg0.selectionEnd;
                return isLikeNone(ret) ? Number.MAX_SAFE_INTEGER : (ret) >>> 0;
            }, arguments); },
            __wbg_selectionEnd_895f629ed6a454e0: function() { return handleError(function (arg0) {
                const ret = arg0.selectionEnd;
                return isLikeNone(ret) ? Number.MAX_SAFE_INTEGER : (ret) >>> 0;
            }, arguments); },
            __wbg_selectionStart_770a5f0b31337ab0: function() { return handleError(function (arg0) {
                const ret = arg0.selectionStart;
                return isLikeNone(ret) ? Number.MAX_SAFE_INTEGER : (ret) >>> 0;
            }, arguments); },
            __wbg_selectionStart_7c040d0dd239cf66: function() { return handleError(function (arg0) {
                const ret = arg0.selectionStart;
                return isLikeNone(ret) ? Number.MAX_SAFE_INTEGER : (ret) >>> 0;
            }, arguments); },
            __wbg_setAttribute_5fe717852975bc3c: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4) {
                arg0.setAttribute(getStringFromWasm0(arg1, arg2), getStringFromWasm0(arg3, arg4));
            }, arguments); },
            __wbg_setPointerCapture_041109749f751c42: function() { return handleError(function (arg0, arg1) {
                arg0.setPointerCapture(arg1);
            }, arguments); },
            __wbg_setProperty_7aa282a8694fc8fb: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4) {
                arg0.setProperty(getStringFromWasm0(arg1, arg2), getStringFromWasm0(arg3, arg4));
            }, arguments); },
            __wbg_setProperty_fd7efafc1e4b962d: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6) {
                arg0.setProperty(getStringFromWasm0(arg1, arg2), getStringFromWasm0(arg3, arg4), getStringFromWasm0(arg5, arg6));
            }, arguments); },
            __wbg_setSelectionRange_5a2a4cdf419494cc: function() { return handleError(function (arg0, arg1, arg2) {
                arg0.setSelectionRange(arg1 >>> 0, arg2 >>> 0);
            }, arguments); },
            __wbg_setSelectionRange_e5054a66b16fd71f: function() { return handleError(function (arg0, arg1, arg2) {
                arg0.setSelectionRange(arg1 >>> 0, arg2 >>> 0);
            }, arguments); },
            __wbg_setTimeout_0708210f06881cba: function() { return handleError(function (arg0, arg1) {
                const ret = arg0.setTimeout(arg1);
                return ret;
            }, arguments); },
            __wbg_set_3912bdb7f7ef34c4: function() { return handleError(function (arg0, arg1, arg2) {
                const ret = Reflect.set(arg0, arg1, arg2);
                return ret;
            }, arguments); },
            __wbg_set_adoptedStyleSheets_afe207c53981a584: function(arg0, arg1) {
                arg0.adoptedStyleSheets = arg1;
            },
            __wbg_set_block_d86256fedf28bf4d: function(arg0, arg1) {
                arg0.block = __wbindgen_enum_ScrollLogicalPosition[arg1];
            },
            __wbg_set_bubbles_6a7e974cbc913371: function(arg0, arg1) {
                arg0.bubbles = arg1 !== 0;
            },
            __wbg_set_bubbles_82443ba6e164161a: function(arg0, arg1) {
                arg0.bubbles = arg1 !== 0;
            },
            __wbg_set_cancelable_a353d6dfc9f83648: function(arg0, arg1) {
                arg0.cancelable = arg1 !== 0;
            },
            __wbg_set_checked_28a71bede4462358: function(arg0, arg1) {
                arg0.checked = arg1 !== 0;
            },
            __wbg_set_className_4fe81083cad11bf1: function(arg0, arg1, arg2) {
                arg0.className = getStringFromWasm0(arg1, arg2);
            },
            __wbg_set_composed_e4a37cb5c286f643: function(arg0, arg1) {
                arg0.composed = arg1 !== 0;
            },
            __wbg_set_composed_f44c844c1c82c3af: function(arg0, arg1) {
                arg0.composed = arg1 !== 0;
            },
            __wbg_set_cssText_39bf75040c161cdc: function(arg0, arg1, arg2) {
                arg0.cssText = getStringFromWasm0(arg1, arg2);
            },
            __wbg_set_disabled_37916229cb9f80af: function(arg0, arg1) {
                arg0.disabled = arg1 !== 0;
            },
            __wbg_set_draggable_33f4af3bc33e0cc3: function(arg0, arg1) {
                arg0.draggable = arg1 !== 0;
            },
            __wbg_set_hidden_26a8efad94b8802b: function(arg0, arg1) {
                arg0.hidden = arg1 !== 0;
            },
            __wbg_set_id_5c193a9f21ed819c: function(arg0, arg1, arg2) {
                arg0.id = getStringFromWasm0(arg1, arg2);
            },
            __wbg_set_inert_a40dfbd193d12658: function(arg0, arg1) {
                arg0.inert = arg1 !== 0;
            },
            __wbg_set_inline_be388bbc84c26bd2: function(arg0, arg1) {
                arg0.inline = __wbindgen_enum_ScrollLogicalPosition[arg1];
            },
            __wbg_set_key_8ec08d0017b1f784: function(arg0, arg1, arg2) {
                arg0.key = getStringFromWasm0(arg1, arg2);
            },
            __wbg_set_label_716e420dc62654f2: function(arg0, arg1, arg2) {
                arg0.label = getStringFromWasm0(arg1, arg2);
            },
            __wbg_set_max_1bb1d713802d159d: function(arg0, arg1, arg2) {
                arg0.max = getStringFromWasm0(arg1, arg2);
            },
            __wbg_set_min_b168bc08ee5ca168: function(arg0, arg1, arg2) {
                arg0.min = getStringFromWasm0(arg1, arg2);
            },
            __wbg_set_mode_dd86f0b0ac056f97: function(arg0, arg1) {
                arg0.mode = __wbindgen_enum_ShadowRootMode[arg1];
            },
            __wbg_set_name_6fe92b61b726912c: function(arg0, arg1, arg2) {
                arg0.name = getStringFromWasm0(arg1, arg2);
            },
            __wbg_set_prevent_scroll_258a60f25a9beff8: function(arg0, arg1) {
                arg0.preventScroll = arg1 !== 0;
            },
            __wbg_set_rows_3fbe076bb76b4e8a: function(arg0, arg1) {
                arg0.rows = arg1 >>> 0;
            },
            __wbg_set_scrollLeft_3a87b9515ce1d5cf: function(arg0, arg1) {
                arg0.scrollLeft = arg1;
            },
            __wbg_set_scrollTop_04fb2517828073d8: function(arg0, arg1) {
                arg0.scrollTop = arg1;
            },
            __wbg_set_scrollTop_b08a231c65b59fea: function(arg0, arg1) {
                arg0.scrollTop = arg1;
            },
            __wbg_set_selectedIndex_ee8915a356512cee: function(arg0, arg1) {
                arg0.selectedIndex = arg1;
            },
            __wbg_set_tabIndex_253cef2e94efdd0d: function(arg0, arg1) {
                arg0.tabIndex = arg1;
            },
            __wbg_set_textContent_b11854f3557883d6: function(arg0, arg1, arg2) {
                arg0.textContent = arg1 === 0 ? undefined : getStringFromWasm0(arg1, arg2);
            },
            __wbg_set_title_8bb1e155b707120c: function(arg0, arg1, arg2) {
                arg0.title = getStringFromWasm0(arg1, arg2);
            },
            __wbg_set_type_3b891c42d2c0c37c: function(arg0, arg1, arg2) {
                arg0.type = getStringFromWasm0(arg1, arg2);
            },
            __wbg_set_value_59a65e35c3e306b0: function(arg0, arg1, arg2) {
                arg0.value = getStringFromWasm0(arg1, arg2);
            },
            __wbg_set_value_cf84a0334761e526: function(arg0, arg1, arg2) {
                arg0.value = getStringFromWasm0(arg1, arg2);
            },
            __wbg_set_value_e0911ea3daf022eb: function(arg0, arg1, arg2) {
                arg0.value = getStringFromWasm0(arg1, arg2);
            },
            __wbg_shadowRoot_c10f4050c11da437: function(arg0) {
                const ret = arg0.shadowRoot;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_shiftKey_097a44ca79fbb09c: function(arg0) {
                const ret = arg0.shiftKey;
                return ret;
            },
            __wbg_shiftKey_9b141ba8615d9373: function(arg0) {
                const ret = arg0.shiftKey;
                return ret;
            },
            __wbg_showModal_629b128cc0fc7555: function() { return handleError(function (arg0) {
                arg0.showModal();
            }, arguments); },
            __wbg_static_accessor_GLOBAL_5b59c807dad946c8: function() {
                const ret = typeof global === 'undefined' ? undefined : global;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_static_accessor_GLOBAL_THIS_50347cf7bb427660: function() {
                const ret = typeof globalThis === 'undefined' ? undefined : globalThis;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_static_accessor_SELF_88fdba72e177fcf4: function() {
                const ret = typeof self === 'undefined' ? undefined : self;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_static_accessor_WINDOW_7cd050778d82f47e: function() {
                const ret = typeof window === 'undefined' ? undefined : window;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_style_847235b933a84fcb: function(arg0) {
                const ret = arg0.style;
                return ret;
            },
            __wbg_target_433ee26da44f4cd2: function(arg0) {
                const ret = arg0.target;
                return isLikeNone(ret) ? 0 : addToExternrefTable0(ret);
            },
            __wbg_textLength_933cceed8c7fe220: function(arg0) {
                const ret = arg0.textLength;
                return ret;
            },
            __wbg_then_50c4cf7c4d3bbb80: function(arg0, arg1, arg2) {
                const ret = arg0.then(arg1, arg2);
                return ret;
            },
            __wbg_then_e2c8d38f1d0ac48e: function(arg0, arg1) {
                const ret = arg0.then(arg1);
                return ret;
            },
            __wbg_title_7c5727fef170a462: function(arg0, arg1) {
                const ret = arg1.title;
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg_toggleAttribute_8681c257ccbc49c8: function() { return handleError(function (arg0, arg1, arg2, arg3) {
                const ret = arg0.toggleAttribute(getStringFromWasm0(arg1, arg2), arg3 !== 0);
                return ret;
            }, arguments); },
            __wbg_top_30d1c216e846c066: function(arg0) {
                const ret = arg0.top;
                return ret;
            },
            __wbg_value_6a8c75e3417f13c9: function(arg0, arg1) {
                const ret = arg1.value;
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg_value_78b1ff7a74efc502: function(arg0, arg1) {
                const ret = arg1.value;
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg_value_e81cbe260e58a606: function(arg0, arg1) {
                const ret = arg1.value;
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg_value_fad77207e2023680: function(arg0, arg1) {
                const ret = arg1.value;
                const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
                const len1 = WASM_VECTOR_LEN;
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 1, len1, true);
                getDataViewMemory0().setInt32((arg0 >>> 0) + 4 * 0, ptr1, true);
            },
            __wbg_width_f01d7ebe359b0aab: function(arg0) {
                const ret = arg0.width;
                return ret;
            },
            __wbg_writeText_89fc3084a5db4094: function(arg0, arg1, arg2) {
                const ret = arg0.writeText(getStringFromWasm0(arg1, arg2));
                return ret;
            },
            __wbg_x_9bdad32803631eb2: function(arg0) {
                const ret = arg0.x;
                return ret;
            },
            __wbg_y_aa3362ea2e81ad47: function(arg0) {
                const ret = arg0.y;
                return ret;
            },
            __wbindgen_generic_0000000000000001: function(arg0, arg1) {
                // Cast intrinsic for `Closure(Closure { owned: true, function: Function { arguments: [Externref], shim_idx: 21, ret: NamedExternref("Promise<any>"), inner_ret: Some(NamedExternref("Promise<any>")) }, mutable: false }) -> Externref`.
                const ret = makeClosure(arg0, arg1, __wasm_bindgen_func_elem_2470);
                return ret;
            },
            __wbindgen_generic_0000000000000002: function(arg0, arg1) {
                // Cast intrinsic for `Closure(Closure { owned: true, function: Function { arguments: [Externref], shim_idx: 45, ret: Result(Unit), inner_ret: Some(Result(Unit)) }, mutable: true }) -> Externref`.
                const ret = makeMutClosure(arg0, arg1, __wasm_bindgen_func_elem_1125);
                return ret;
            },
            __wbindgen_generic_0000000000000003: function(arg0, arg1) {
                // Cast intrinsic for `Closure(Closure { owned: true, function: Function { arguments: [NamedExternref("Event")], shim_idx: 13, ret: Unit, inner_ret: Some(Unit) }, mutable: false }) -> Externref`.
                const ret = makeClosure(arg0, arg1, __wasm_bindgen_func_elem_3825);
                return ret;
            },
            __wbindgen_generic_0000000000000004: function(arg0, arg1) {
                // Cast intrinsic for `Closure(Closure { owned: true, function: Function { arguments: [], shim_idx: 15, ret: Unit, inner_ret: Some(Unit) }, mutable: false }) -> Externref`.
                const ret = makeClosure(arg0, arg1, __wasm_bindgen_func_elem_4063);
                return ret;
            },
            __wbindgen_generic_0000000000000005: function(arg0, arg1) {
                // Cast intrinsic for `Closure(Closure { owned: true, function: Function { arguments: [], shim_idx: 194, ret: Unit, inner_ret: Some(Unit) }, mutable: true }) -> Externref`.
                const ret = makeMutClosure(arg0, arg1, __wasm_bindgen_func_elem_3894);
                return ret;
            },
            __wbindgen_generic_0000000000000006: function(arg0, arg1) {
                // Cast intrinsic for `Ref(String) -> Externref`.
                const ret = getStringFromWasm0(arg0, arg1);
                return ret;
            },
            __wbindgen_init_externref_table: function() {
                const table = wasm.__wbindgen_externrefs;
                table.set(0, undefined);
                table.set(1024, undefined);
                table.set(1025, null);
                table.set(1026, true);
                table.set(1027, false);
            },
        };
        return {
            __proto__: null,
            "./contacts_bg.js": import0,
        };
    }

    function __wasm_bindgen_func_elem_4063(arg0, arg1) {
        wasm.__wasm_bindgen_func_elem_4063(arg0, arg1);
    }

    function __wasm_bindgen_func_elem_3894(arg0, arg1) {
        wasm.__wasm_bindgen_func_elem_3894(arg0, arg1);
    }

    function __wasm_bindgen_func_elem_3825(arg0, arg1, arg2) {
        wasm.__wasm_bindgen_func_elem_3825(arg0, arg1, arg2);
    }

    function __wasm_bindgen_func_elem_2470(arg0, arg1, arg2) {
        const ret = wasm.__wasm_bindgen_func_elem_2470(arg0, arg1, arg2);
        return ret;
    }

    function __wasm_bindgen_func_elem_1194(arg0, arg1, arg2, arg3) {
        wasm.__wasm_bindgen_func_elem_1194(arg0, arg1, arg2, arg3);
    }

    function __wasm_bindgen_func_elem_1125(arg0, arg1, arg2) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16) >>> 0;
            wasm.__wasm_bindgen_func_elem_1125(retptr, arg0, arg1, arg2);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            if (r1) {
                throw takeFromExternrefTable0(r0);
            }
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }


    const __wbindgen_enum_ScrollLogicalPosition = ["start", "center", "end", "nearest"];


    const __wbindgen_enum_ShadowRootMode = ["open", "closed"];

    function addToExternrefTable0(obj) {
        const idx = wasm.__wbindgen_export4();
        wasm.__wbindgen_externrefs.set(idx, obj);
        return idx;
    }

    const CLOSURE_DTORS = (typeof FinalizationRegistry === 'undefined')
        ? { register: () => {}, unregister: () => {} }
        : new FinalizationRegistry(state => wasm.__wbindgen_export6(state.a, state.b));

    function debugString(val) {
        switch (typeof val) {
            // primitive types
            case 'number':
            case 'boolean':
            case 'undefined':
            return `${val}`;
            case 'string':
            return JSON.stringify(val);
            case 'bigint':
            return `${val}n`;
            case 'symbol':
            return val.description !== undefined
                ? `Symbol(${val.description})`
                : 'Symbol';
            case 'function':
            return typeof val.name === 'string' && val.name !== ''
                ? `Function(${val.name})`
                : 'Function';
            case 'object': {
                if (val === null) {
                    return 'null';
                }
                // objects
                if (Array.isArray(val)) {
                    return '[' + Array.from(val, debugString).join(', ') + ']';
                }
                // errors
                if (val instanceof Error) {
                    return `${val.name}: ${val.message}\n${val.stack}`;
                }

                const toStringOutput = toString.call(val);
                // Test for built-in
                const className = /\[object ([^\]]+)\]/.exec(toStringOutput)?.[1];

                // Failed to match the standard '[object ClassName]'
                if (className === undefined) {
                    return toStringOutput;
                }
                if (className === 'Object') {
                    // we're a user defined class or Object
                    // JSON.stringify avoids problems with cycles, and is generally much
                    // easier than looping through ownProperties of `val`.
                    try {
                        return 'Object(' + JSON.stringify(val) + ')';
                    } catch (_) {
                        return 'Object';
                    }
                }
                // TODO we could test for more things here, like `Set`s and `Map`s.
                return className;
            }
            // Per MDN: 'This list of values is exhaustive.'
            // https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Operators/typeof#description
        }
    }

    function getArrayU8FromWasm0(ptr, len) {
        ptr = ptr >>> 0;
        return getUint8ArrayMemory0().subarray(ptr / 1, ptr / 1 + len);
    }

    let cachedDataViewMemory0 = null;
    function getDataViewMemory0() {
        if (cachedDataViewMemory0 === null || cachedDataViewMemory0.buffer.detached === true || (cachedDataViewMemory0.buffer.detached === undefined && cachedDataViewMemory0.buffer !== wasm.memory.buffer)) {
            cachedDataViewMemory0 = new DataView(wasm.memory.buffer);
        }
        return cachedDataViewMemory0;
    }

    function getStringFromWasm0(ptr, len) {
        ptr = ptr >>> 0;
        if (len <= 12) {
            const mem = getUint8ArrayMemory0();
            const end = ptr + len;
            let str = '';
            let i = ptr;
            for (; i + 4 <= end; i += 4) {
                const a = mem[i], b = mem[i + 1], c = mem[i + 2], d = mem[i + 3];
                if ((a | b | c | d) > 0x7F) break;
                str += String.fromCharCode(a, b, c, d);
            }
            for (; i < end; i++) {
                if (mem[i] > 0x7F) break;
                str += String.fromCharCode(mem[i]);
            }
            if (i === end) return str;
        }
        return decodeText(getUint8ArrayMemory0().subarray(ptr, ptr + len));
    }

    let cachedUint8ArrayMemory0 = null;
    function getUint8ArrayMemory0() {
        if (cachedUint8ArrayMemory0 === null || cachedUint8ArrayMemory0.byteLength === 0) {
            cachedUint8ArrayMemory0 = new Uint8Array(wasm.memory.buffer);
        }
        return cachedUint8ArrayMemory0;
    }

    function handleError(f, args) {
        try {
            return f.apply(this, args);
        } catch (e) {
            const idx = addToExternrefTable0(e);
            wasm.__wbindgen_export5(idx);
            return null;
        }
    }

    function isLikeNone(x) {
        return x === undefined || x === null;
    }

    function makeClosure(arg0, arg1, f) {
        const state = { a: arg0, b: arg1, cnt: 1 };
        const real = (...args) => {

            // First up with a closure we increment the internal reference
            // count. This ensures that the Rust closure environment won't
            // be deallocated while we're invoking it.
            state.cnt++;
            try {
                return f(state.a, state.b, ...args);
            } finally {
                real._wbg_cb_unref();
            }
        };
        real._wbg_cb_unref = () => {
            if (--state.cnt === 0) {
                wasm.__wbindgen_export6(state.a, state.b);
                state.a = 0;
                CLOSURE_DTORS.unregister(state);
            }
        };
        CLOSURE_DTORS.register(real, state, state);
        return real;
    }

    function makeMutClosure(arg0, arg1, f) {
        const state = { a: arg0, b: arg1, cnt: 1 };
        const real = (...args) => {

            // First up with a closure we increment the internal reference
            // count. This ensures that the Rust closure environment won't
            // be deallocated while we're invoking it.
            state.cnt++;
            const a = state.a;
            state.a = 0;
            try {
                return f(a, state.b, ...args);
            } finally {
                state.a = a;
                real._wbg_cb_unref();
            }
        };
        real._wbg_cb_unref = () => {
            if (--state.cnt === 0) {
                wasm.__wbindgen_export6(state.a, state.b);
                state.a = 0;
                CLOSURE_DTORS.unregister(state);
            }
        };
        CLOSURE_DTORS.register(real, state, state);
        return real;
    }

    function passStringToWasm0(arg, malloc, realloc) {
        if (realloc === undefined) {
            const buf = cachedTextEncoder.encode(arg);
            const ptr = malloc(buf.length, 1) >>> 0;
            getUint8ArrayMemory0().subarray(ptr, ptr + buf.length).set(buf);
            WASM_VECTOR_LEN = buf.length;
            return ptr;
        }

        let len = arg.length;
        let ptr = malloc(len, 1) >>> 0;

        const mem = getUint8ArrayMemory0();

        let offset = 0;

        for (; offset < len; offset++) {
            const code = arg.charCodeAt(offset);
            if (code > 0x7F) break;
            mem[ptr + offset] = code;
        }
        if (offset !== len) {
            if (offset !== 0) {
                arg = arg.slice(offset);
            }
            ptr = realloc(ptr, len, len = offset + arg.length * 3, 1) >>> 0;
            const view = getUint8ArrayMemory0().subarray(ptr + offset, ptr + len);
            const ret = cachedTextEncoder.encodeInto(arg, view);

            offset += ret.written;
            ptr = realloc(ptr, len, offset, 1) >>> 0;
        }

        WASM_VECTOR_LEN = offset;
        return ptr;
    }

    function takeFromExternrefTable0(idx) {
        const value = wasm.__wbindgen_externrefs.get(idx);
        wasm.__wbindgen_export7(idx);
        return value;
    }

    let cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true });
    cachedTextDecoder.decode();
    function decodeText(bytes) {
        return cachedTextDecoder.decode(bytes);
    }

    const cachedTextEncoder = new TextEncoder();

    if (!('encodeInto' in cachedTextEncoder)) {
        cachedTextEncoder.encodeInto = function (arg, view) {
            const buf = cachedTextEncoder.encode(arg);
            view.set(buf);
            return {
                read: arg.length,
                written: buf.length
            };
        };
    }

    let WASM_VECTOR_LEN = 0;

    let wasmModule, wasmInstance, wasm;
    function __wbg_finalize_init(instance, module) {
        wasmInstance = instance;
        wasm = instance.exports;
        wasmModule = module;
        cachedDataViewMemory0 = null;
        cachedUint8ArrayMemory0 = null;
        wasm.__wbindgen_start();
        return wasm;
    }

    async function __wbg_load(module, imports) {
        if (typeof Response === 'function' && module instanceof Response) {
            if (!module.ok) {
                throw new Error(`failed to fetch Wasm: ${module.status} ${module.statusText} fetching '${module.url}'`);
            }

            if (typeof WebAssembly.instantiateStreaming === 'function') {
                try {
                    return await WebAssembly.instantiateStreaming(module, imports);
                } catch (e) {
                    const validResponse = expectedResponseType(module.type);

                    if (validResponse && module.headers.get('Content-Type') !== 'application/wasm') {
                        console.warn("`WebAssembly.instantiateStreaming` failed because your server does not serve Wasm with `application/wasm` MIME type. Falling back to `WebAssembly.instantiate` which is slower. Original error:\n", e);

                    } else { throw e; }
                }
            }

            const bytes = await module.arrayBuffer();
            return await WebAssembly.instantiate(bytes, imports);
        } else {
            const instance = await WebAssembly.instantiate(module, imports);

            if (instance instanceof WebAssembly.Instance) {
                return { instance, module };
            } else {
                return instance;
            }
        }

        function expectedResponseType(type) {
            switch (type) {
                case 'basic': case 'cors': case 'default': return true;
            }
            return false;
        }
    }

    function initSync(module) {
        if (wasm !== undefined) return wasm;


        if (module !== undefined) {
            if (Object.getPrototypeOf(module) === Object.prototype) {
                ({module} = module)
            } else {
                console.warn('using deprecated parameters for `initSync()`; pass a single object instead')
            }
        }

        const imports = __wbg_get_imports();
        if (!(module instanceof WebAssembly.Module)) {
            module = new WebAssembly.Module(module);
        }
        const instance = new WebAssembly.Instance(module, imports);
        return __wbg_finalize_init(instance, module);
    }

    let __wbg_init_promise;
    async function __wbg_init(module_or_path) {
        if (wasm !== undefined) return wasm;
        if (__wbg_init_promise === undefined) {
            __wbg_init_promise = __wbg_init_once(module_or_path);
            __wbg_init_promise.catch(() => { __wbg_init_promise = undefined; });
        }
        return __wbg_init_promise;
    }

    async function __wbg_init_once(module_or_path) {

        if (module_or_path !== undefined) {
            if (Object.getPrototypeOf(module_or_path) === Object.prototype) {
                ({module_or_path} = module_or_path)
            } else {
                console.warn('using deprecated parameters for the initialization function; pass a single object instead')
            }
        }

        if (module_or_path === undefined && script_src !== undefined) {
            module_or_path = script_src.replace(/\.js$/, "_bg.wasm");
        }
        const imports = __wbg_get_imports();

        if (typeof module_or_path === 'string' || (typeof Request === 'function' && module_or_path instanceof Request) || (typeof URL === 'function' && module_or_path instanceof URL)) {
            module_or_path = fetch(module_or_path);
        }

        const { instance, module } = await __wbg_load(await module_or_path, imports);

        return __wbg_finalize_init(instance, module);
    }

    return Object.assign(__wbg_init, { initSync }, exports);
})({ __proto__: null });
