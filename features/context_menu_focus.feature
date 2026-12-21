@PA-I69
Feature: Context menu targets the project under the pointer
  As a developer working through a list of projects
  I want the project I open a menu on to become the focused project
  So that I can see exactly what an action will affect

  Scenario: Opening the menu shows that project
    Given the details of one project are showing
    When the developer opens the menu on a different project
    Then that project is focused and its details are shown

  Scenario: A checked group keeps its members
    Given several projects are checked
    When the developer opens the menu on one of the checked projects
    Then the checked projects stay checked
    And the menu actions name the checked group as their scope

  Scenario: A project outside the checked group is acted on alone
    Given several projects are checked
    When the developer opens the menu on an unchecked project
    Then the menu actions name only that project
    And the checked projects stay checked

  Scenario: The keyboard opens and dismisses the menu
    Given a project row has keyboard focus
    When the developer opens the menu from the keyboard and dismisses it
    Then focus returns to the same project
