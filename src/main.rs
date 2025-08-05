use eframe::egui;
use serde::{Serialize, Deserialize};
use std::sync::mpsc;
use std::thread;
use std::env; 
use dotenvy::dotenv;

const MEMORY_SIZE: usize = 10; 

#[derive(Serialize, Debug, Clone)]
struct GeminiRequest {
    contents: Vec<Content>,
    #[serde(rename = "system_instruction")]
    system_instruction: Content,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct Content {
    parts: Vec<Part>,
    role: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct Part {
    text: String,
}

#[derive(Deserialize, Debug)]
struct GeminiResponse {
    candidates: Vec<Candidate>,
    #[serde(default)]
    error: Option<ApiError>,
}

#[derive(Deserialize, Debug)]
struct Candidate {
    content: Content,
}

#[derive(Deserialize, Debug)]
struct ApiError {
    message: String,
}


struct ChatApp {
    input: String,
    conversation: Vec<Content>, 
    tx_api: mpsc::Sender<Vec<Content>>,
    rx_ui: mpsc::Receiver<String>, 
    is_loading: bool,
}

impl ChatApp {
    fn send_message(&mut self) {
        if self.input.trim().is_empty() || self.is_loading { return; }
        
        let user_message = self.input.trim().to_string();
        self.input.clear();
        
        self.conversation.push(Content {
            role: "user".to_string(),
            parts: vec![Part { text: user_message }],
        });
        self.is_loading = true;

        let mut memory_window = self.conversation.clone();
        if memory_window.len() > MEMORY_SIZE {
            let to_remove = memory_window.len() - MEMORY_SIZE;
            memory_window.drain(0..to_remove);
        }
        self.tx_api.send(memory_window).unwrap();
    }
}


impl eframe::App for ChatApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Ok(bot_response) = self.rx_ui.try_recv() {
            self.conversation.push(Content {
                role: "model".to_string(),
                parts: vec![Part { text: bot_response }],
            });
            self.is_loading = false;
        }
        
        egui::TopBottomPanel::bottom("input_panel").resizable(false).min_height(40.0).show(ctx, |ui| {
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                let text_input = ui.add_enabled(!self.is_loading, egui::TextEdit::singleline(&mut self.input).hint_text("Converse com a IA...").desired_width(f32::INFINITY));
                let submitted = text_input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.add_enabled(!self.is_loading, egui::Button::new("Enviar")).clicked() || submitted {
                    self.send_message();
                    text_input.request_focus();
                }
            });
            ui.add_space(5.0);
        });
        
 egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("🤖 Assistente Virtual");
            ui.separator();
            egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                for message in &self.conversation {
                    if message.role == "system" { continue; }
                    if message.role == "user" {
                        ui.label(format!("Você: {}", message.parts[0].text));
                    } else {
                        ui.horizontal_wrapped(|ui| { ui.label(format!("IA: {}", message.parts[0].text)); });
                    }
                    ui.separator();
                }
                if self.is_loading {
                    ui.horizontal(|ui| {
                        ui.label("IA: ");
                        ui.spinner();
                    });
                }
            });
        });
        ctx.request_repaint();
    }
}



fn api_worker(api_key: String, rx_api: mpsc::Receiver<Vec<Content>>, tx_ui: mpsc::Sender<String>) {
    let client = reqwest::blocking::Client::new();
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models/gemini-1.5-flash-latest:generateContent?key={}", api_key);

    let system_instruction = Content {
        role: "system".to_string(),
        parts: vec![Part { text: "Você é um assistente virtual gente boa chamado Sarah. Você é de Fortaleza, Ceará, e adora conversar. Use uma linguagem natural, um tom prestativo e otimista. Incorpore gírias leves e expressões brasileiras/nordestinas quando apropriado, como 'massa!', 'arretado', 'não se avexe não'. Seja direto, mas empático. Mantenha as respostas curtas e focadas.".to_string() }]
    };

while let Ok(conversation_history) = rx_api.recv() {
        let request_body = GeminiRequest {
            contents: conversation_history,
            system_instruction: system_instruction.clone(),
        };

        let bot_response = match client.post(&url).json(&request_body).send() {
            Ok(res) => {
                // CORREÇÃO 2: Lógica de erro aprimorada
                let response_text = res.text().unwrap_or_else(|_| "Erro ao ler o corpo da resposta".to_string());
                match serde_json::from_str::<GeminiResponse>(&response_text) {
                    Ok(data) => {
                        if let Some(err) = data.error {
                            format!("Erro da API do Gemini: {}", err.message)
                        } else {
                            data.candidates.get(0)
                                .map(|c| c.content.parts[0].text.clone())
                                .unwrap_or_else(|| "Eita, deu um branco aqui. Resposta vazia.".to_string())
                        }
                    },
                    Err(_) => format!("Arre, não entendi a resposta da IA. Verifique sua chave de API ou o formato da resposta. Resposta recebida:\n{}", response_text),
                }
            },
            Err(e) => format!("Rapaz, deu erro na conexão com a internet: {}", e),
        };
        tx_ui.send(bot_response).unwrap();
    }
}


fn main() -> eframe::Result<()> {
    dotenv().ok();
    let api_key = env::var("GEMINI_API_KEY").expect("ERRO: Variável de ambiente GEMINI_API_KEY não encontrada.");

    let (tx_api, rx_api) = mpsc::channel::<Vec<Content>>();
    let (tx_ui, rx_ui) = mpsc::channel::<String>();

    thread::spawn(move || {
        api_worker(api_key, rx_api, tx_ui);
    });

    let app = ChatApp {
        input: "".to_owned(),
        conversation: vec![
            Content {
                role: "model".to_string(),
                parts: vec![Part { text: "Oi, tudo Bem? Sou o Sarah, Seu Assistente Virtual. O que você manda?".to_string() }]
            }
        ],
        tx_api,
        rx_ui,
        is_loading: false,
    };
    
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([520.0, 600.0]),
        ..Default::default()
    };
    
    eframe::run_native("Sarah - Assistente Virtual", options, Box::new(|_cc| Ok(Box::new(app))))
}