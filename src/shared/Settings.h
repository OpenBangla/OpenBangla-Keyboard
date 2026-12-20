/*
 *  OpenBangla Keyboard
 *  Copyright (C) 2015-2018 Muhammad Mominul Huque <mominul2082@gmail.com>
 *
 *  This program is free software: you can redistribute it and/or modify
 *  it under the terms of the GNU General Public License as published by
 *  the Free Software Foundation, either version 3 of the License, or
 *  (at your option) any later version.
 *
 *  This program is distributed in the hope that it will be useful,
 *  but WITHOUT ANY WARRANTY; without even the implied warranty of
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 *  GNU General Public License for more details.
 *
 *  You should have received a copy of the GNU General Public License
 *  along with this program.  If not, see <http://www.gnu.org/licenses/>.
 */

#ifndef SETTINGS_H
#define SETTINGS_H

class QSettings;

class QPoint;

class QString;

class Settings {
  QSettings *setting;
public:
  Settings();

  ~Settings();

  void setTopBarWindowPosition(QPoint pos);

  QPoint getTopBarWindowPosition();

  void setTopBarVisibility(bool b);

  bool getTopBarVisibility();

  void setTrayInfoCount(uint b);

  uint getTrayInfoCount();

  void setLayoutViewerWindowPosition(QPoint pos);

  QPoint getLayoutViewerWindowPosition();

  void setLayoutName(QString name);

  QString getLayoutName();

  void setLayoutPath(QString path);

  QString getLayoutPath();

  void setEnterKeyClosesPrevWin(bool b);

  bool getEnterKeyClosesPrevWin();

  void setShowPrevWinFixed(bool b);

  bool getShowPrevWinFixed();

  void setAutoVowelFormFixed(bool b);

  bool getAutoVowelFormFixed();

  void setAutoChandraPosFixed(bool b);

  bool getAutoChandraPosFixed();

  void setTraditionalKarFixed(bool b);

  bool getTraditionalKarFixed();

  void setNumberPadFixed(bool b);

  bool getNumberPadFixed();

  void setOldReph(bool b);

  bool getOldReph();

  void setCandidateWinHorizontal(bool c);

  bool getCandidateWinHorizontal();

  void setShowCWPhonetic(bool b);

  bool getShowCWPhonetic();

  void setSuggestionIncludeEnglish(bool b);

  bool getSuggestionIncludeEnglish();

  void setShiftSpaceCommitEnglish(bool b);

  bool getShiftSpaceCommitEnglish();

  void setFixedOldKarOrder(bool b);

  bool getFixedOldKarOrder();

  void setANSIEncoding(bool b);

  bool getANSIEncoding();

  void setSmartQuoting(bool b);

  bool getSmartQuoting();

  void setPreviousUserDataRemains(bool b);

  bool getPreviousUserDataRemains();
};

/* Global */
extern Settings *gSettings;

#endif /* end of include guard: SETTINGS_H */
